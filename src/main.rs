// A stand-in for DNA Calc's published object: who calls, and who holds it?
use std::{cell::RefCell,collections::HashMap,sync::atomic::{AtomicI32,AtomicUsize,Ordering::SeqCst},time::{Duration,Instant}};
use windows::{core::*,Win32::{Foundation::*,Media::{HTASK,Audio::*},System::{Com::*,Ole::*,Threading::*,Variant::*,Diagnostics::ToolHelp::*},UI::WindowsAndMessaging::*}};
static HELD:AtomicI32=AtomicI32::new(0); static MADE:AtomicUsize=AtomicUsize::new(0);
thread_local!{static START:Instant=Instant::now(); static SEEN:RefCell<HashMap<u32,(String,usize)>>=RefCell::default();}
fn say(s:String){START.with(|t|println!("{:6} ms  held {:2} made {:2}  {s}",t.elapsed().as_millis(),HELD.load(SeqCst),MADE.load(SeqCst)))}
#[implement(IDispatch,IExternalConnection,Agile=false)] struct Book;
impl IDispatch_Impl for Book_Impl{
 fn GetTypeInfoCount(&self)->Result<u32>{Ok(0)}
 fn GetTypeInfo(&self,_:u32,_:u32)->Result<ITypeInfo>{Err(E_NOTIMPL.into())}
 fn GetIDsOfNames(&self,_:*const GUID,_:*const PCWSTR,n:u32,_:u32,out:*mut i32)->Result<()>{for i in 0..n as usize{unsafe{*out.add(i)=1}}Ok(())}
 fn Invoke(&self,_:i32,_:*const GUID,_:u32,_:DISPATCH_FLAGS,_:*const DISPPARAMS,r:*mut VARIANT,_:*mut EXCEPINFO,_:*mut u32)->Result<()>{if !r.is_null(){unsafe{*r=VARIANT::from("Jobs.xlsx")}}Ok(())}
}
impl IExternalConnection_Impl for Book_Impl{
 fn AddConnection(&self,k:u32,_:u32)->u32{if k&1!=0{MADE.fetch_add(1,SeqCst);HELD.fetch_add(1,SeqCst);say("connection added".into())}HELD.load(SeqCst) as u32}
 fn ReleaseConnection(&self,k:u32,_:u32,_:BOOL)->u32{if k&1!=0{HELD.fetch_sub(1,SeqCst);say("connection released".into())}HELD.load(SeqCst) as u32}
}
fn parents()->HashMap<u32,(u32,String)>{let mut m=HashMap::new();unsafe{let s=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0).unwrap();let mut e=PROCESSENTRY32W{dwSize:size_of::<PROCESSENTRY32W>() as u32,..Default::default()};
 if Process32FirstW(s,&mut e).is_ok(){loop{let n=e.szExeFile.iter().position(|c|*c==0).unwrap_or(0);m.insert(e.th32ProcessID,(e.th32ParentProcessID,String::from_utf16_lossy(&e.szExeFile[..n])));if Process32NextW(s,&mut e).is_err(){break}}}let _=CloseHandle(s);}m}
fn caller(thread:u32)->(u32,String){unsafe{let Ok(h)=OpenThread(THREAD_QUERY_LIMITED_INFORMATION,false,thread)else{return(0,format!("thread {thread} can't be opened"))};let pid=GetProcessIdOfThread(h);let _=CloseHandle(h);
 if let Some(n)=SEEN.with_borrow(|s|s.get(&pid).map(|x|x.0.clone())){return(pid,n)}
 let t=Instant::now();let all=parents();let mut chain=vec![];let mut at=pid;for _ in 0..6{let Some((up,n))=all.get(&at)else{break};chain.push(n.clone());if *up==0||*up==at{break}at=*up}
 (pid,format!("{} (looked up in {} us)",chain.join(" <- "),t.elapsed().as_micros()))}}
#[implement(IMessageFilter,Agile=false)] struct Filter;
impl IMessageFilter_Impl for Filter_Impl{
 fn HandleInComingCall(&self,kind:u32,task:HTASK,_:u32,_:*const INTERFACEINFO)->u32{let (pid,name)=caller(task.0 as usize as u32);
  let first=SEEN.with_borrow_mut(|s|{let e=s.entry(pid).or_insert((name.clone(),0));e.1+=1;e.1==1});if first{say(format!("FIRST CALL kind {kind} from pid {pid}: {name}"))}SERVERCALL_ISHANDLED.0 as u32}
 fn RetryRejectedCall(&self,_:HTASK,_:u32,_:u32)->u32{u32::MAX}
 fn MessagePending(&self,_:HTASK,_:u32,_:u32)->u32{PENDINGMSG_WAITDEFPROCESS.0 as u32}
}
fn main()->Result<()>{unsafe{
 let a:Vec<String>=std::env::args().collect();let secs:u64=a[2].parse().unwrap();START.with(|_|());
 CoInitializeEx(None,COINIT_APARTMENTTHREADED).ok()?;let book:IDispatch=Book.into();
 let filter:IMessageFilter=Filter.into();let mut old=None;CoRegisterMessageFilter(&filter,Some(&mut old))?;
 let rot=GetRunningObjectTable(0)?;let mk=CreateFileMoniker(&HSTRING::from(a[1].as_str()))?;let c=rot.Register(ROT_FLAGS(0),&book,&mk)?;say("published".into());
 let end=Instant::now()+Duration::from_secs(secs);let mut last=(0,0);
 while Instant::now()<end{let mut m=MSG::default();while PeekMessageW(&mut m,None,0,0,PM_REMOVE).as_bool(){let _=TranslateMessage(&m);DispatchMessageW(&m);}
  let now=(HELD.load(SeqCst),SEEN.with_borrow(|s|s.len()));if now!=last{last=now;say("changed".into())}
  MsgWaitForMultipleObjects(None,false,50,QS_ALLINPUT);}
 SEEN.with_borrow(|s|for(p,(n,c))in s{say(format!("pid {p} made {c} calls: {n}"))});rot.Revoke(c)?;Ok(())}}

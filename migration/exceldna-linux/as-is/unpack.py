"""Takes the managed libraries and .dna out of a packed Windows .xll of Excel-DNA (PE resources, LZMA). usage: unpack.py <xll> <folder>"""
import lzma,os,struct,sys,pefile
pe=pefile.PE(sys.argv[1]); out=sys.argv[2]; os.makedirs(out,exist_ok=True)
for kind in pe.DIRECTORY_ENTRY_RESOURCE.entries:
    k=str(kind.name or kind.id)
    for item in getattr(kind.directory,'entries',[]):
        d=item.directory.entries[0].data.struct; b=pe.get_data(d.OffsetToData,d.Size); n=str(item.name or item.id)
        if k.endswith('_LZMA'):
            props,size=b[:5],b[5:13]; b=lzma.decompress(props+size+b[13:],format=lzma.FORMAT_ALONE)
        if k.split('_')[0] in('ASSEMBLY','DNA','CONFIG','PDB'):
            f=os.path.basename(n)+('.dll' if k.startswith('ASSEMBLY') else '.dna' if k.startswith('DNA') else ''); open(os.path.join(out,f),'wb').write(b)
        print(k,n,len(b),b[:2])

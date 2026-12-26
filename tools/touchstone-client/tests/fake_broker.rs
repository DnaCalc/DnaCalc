//! Native-only: opens local TCP sockets.  A stand-in broker speaks the touchstone/1 frames: it answers every
//! call of function `ID` with its first argument and refuses function `NO`.
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use touchstone_client::{Answer, Arg, Client, Error, Request};

fn read_frame(stream: &mut TcpStream) -> Option<(u8, Value)> {
    let mut size = [0u8; 4];
    stream.read_exact(&mut size).ok()?;
    let size = u32::from_be_bytes(size) as usize;
    let mut body = vec![0u8; size];
    stream.read_exact(&mut body).ok()?;
    Some((body[0], serde_json::from_slice(&body[1..]).unwrap()))
}

fn write_frame(stream: &mut TcpStream, kind: u8, body: &Value) {
    let text = serde_json::to_vec(body).unwrap();
    stream
        .write_all(&((text.len() + 1) as u32).to_be_bytes())
        .unwrap();
    stream.write_all(&[kind]).unwrap();
    stream.write_all(&text).unwrap();
}

fn serve(listener: TcpListener) {
    let (mut stream, _) = listener.accept().unwrap();
    let mut refuse = std::collections::HashSet::new();
    while let Some((kind, body)) = read_frame(&mut stream) {
        match kind {
            b'H' => {
                assert_eq!(body["token"], json!("secret"));
                write_frame(
                    &mut stream,
                    b'H',
                    &json!({"v": "touchstone/1", "server": "fake", "envs": {"e1": {"build": "7"}}}),
                );
            }
            b'S' => {
                let id = body["id"].as_str().unwrap().to_string();
                if body["groups"][0]["f"] == "SERIAL" {
                    assert_eq!(body["opts"]["order"], "serial");
                    write_frame(
                        &mut stream,
                        b'A',
                        &json!({
                            "id": id, "seq": body["seq"], "env": "e1", "w": "w2", "b": 17,
                            "order": "serial", "g": [{"ty": "n", "o": 0, "v": ["3ff0000000000000"]}]
                        }),
                    );
                    write_frame(&mut stream, b'D', &json!({"id": id, "calls": 1}));
                    continue;
                }
                let mut answers = Vec::new();
                for g in body["groups"].as_array().unwrap() {
                    if g["f"] == "NO" {
                        refuse.insert(id.clone());
                        continue;
                    }
                    let width: usize = g["k"].as_str().unwrap().split(',').count();
                    let n = g["n"].as_u64().unwrap() as usize;
                    let v = g["v"].as_array().unwrap();
                    let values: Vec<Value> = (0..n).map(|i| v[i * width].clone()).collect();
                    let kind = if g["k"].as_str().unwrap().starts_with('s') { "t" } else { "n" };
                    let mut answer = json!({"ty": kind.repeat(n), "v": values});
                    if let Some(o) = g.get("o") {
                        answer["o"] = o.clone();
                    } else {
                        answer["i"] = g["i"].clone();
                    }
                    answers.push(answer);
                }
                if refuse.contains(&id) {
                    write_frame(
                        &mut stream,
                        b'X',
                        &json!({"id": id, "code": "refused", "detail": "no such function"}),
                    );
                    continue;
                }
                write_frame(
                    &mut stream,
                    b'A',
                    &json!({"id": id, "seq": body["seq"], "env": "e1", "w": "w1", "g": answers}),
                );
                if body["last"] == json!(true) {
                    write_frame(&mut stream, b'D', &json!({"id": id, "calls": 0}));
                }
            }
            _ => {}
        }
    }
}

fn endpoint_for(listener: &TcpListener) -> PathBuf {
    let port = listener.local_addr().unwrap().port();
    let path = std::env::temp_dir().join(format!("touchstone-endpoint-{port}.json"));
    std::fs::write(
        &path,
        json!({"host": "127.0.0.1", "port": port, "token": "secret"}).to_string(),
    )
    .unwrap();
    path
}

fn client_for(listener: &TcpListener) -> Client {
    let path = endpoint_for(listener);
    let client = Client::connect_endpoint(&path);
    let _ = std::fs::remove_file(&path);
    client.expect("connect to the stand-in broker")
}

#[test]
fn a_dropped_link_replays_the_same_pieces_and_completes_the_original_handle() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let path = endpoint_for(&listener);
    let server = thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        let hello = read_frame(&mut first).unwrap();
        assert_eq!(hello.0, b'H');
        let reply = json!({"v": "touchstone/1", "envs": {"e1": {"build": "7"}}});
        write_frame(&mut first, b'H', &reply);
        let (kind, piece) = read_frame(&mut first).unwrap();
        assert_eq!(kind, b'S');
        assert_eq!(piece["last"], false);
        let id = piece["id"].clone();
        let group = &piece["groups"][0];
        let first_answer = json!({
            "id": id, "seq": 0, "env": "e1",
            "g": [{"o": 0, "ty": "n".repeat(group["n"].as_u64().unwrap() as usize), "v": group["v"]}],
        });
        write_frame(&mut first, b'A', &first_answer);
        let (kind, tail) = read_frame(&mut first).unwrap();
        assert_eq!(kind, b'S');
        assert_eq!(tail["id"], id);
        assert_eq!(tail["seq"], 1);
        assert_eq!(tail["last"], true);
        drop(first);

        let (mut reconnected, _) = listener.accept().unwrap();
        assert_eq!(read_frame(&mut reconnected).unwrap(), hello);
        write_frame(&mut reconnected, b'H', &reply);
        assert_eq!(read_frame(&mut reconnected).unwrap(), (b'S', piece));
        // The live broker replays cached answers for pieces it already evaluated.
        write_frame(&mut reconnected, b'A', &first_answer);
        assert_eq!(read_frame(&mut reconnected).unwrap(), (b'S', tail.clone()));
        let group = &tail["groups"][0];
        write_frame(
            &mut reconnected,
            b'A',
            &json!({
                "id": id, "seq": 1, "env": "e1",
                "g": [{"o": group["o"], "ty": "n".repeat(group["n"].as_u64().unwrap() as usize), "v": group["v"]}],
            }),
        );
        write_frame(&mut reconnected, b'D', &json!({"id": id}));
    });
    let client = Client::connect_endpoint(&path).unwrap();
    let bits = 0x3ff0000000000000..0x3ff0000000000000 + 3000;
    let request = Request::new(
        "ID",
        bits.clone().map(|n| vec![Arg::number_bits(n)]).collect(),
    );
    let reply = client
        .submit(request)
        .and_then(|handle| handle.wait_timeout(Duration::from_secs(5)));
    std::fs::remove_file(path).unwrap();
    let reply = reply.expect("the original handle survived the disconnect");
    assert_eq!(reply.rows, bits.map(Answer::Number).collect::<Vec<_>>());
    assert_eq!(reply.env.as_ref().unwrap()["build"], "7");
    server.join().unwrap();
}

#[test]
fn serial_requests_keep_the_broker_piece_provenance() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let l2 = listener.try_clone().unwrap();
    let server = thread::spawn(move || serve(l2));
    let client = client_for(&listener);
    let mut request = Request::new("SERIAL", vec![vec![Arg::number_bits(1.0f64.to_bits())]]);
    request.order = touchstone_client::Order::Serial;
    let reply = client
        .submit(request)
        .unwrap()
        .wait_timeout(Duration::from_secs(5))
        .expect("serial answer");
    assert!(!reply.request_id.is_empty());
    assert_eq!(reply.rows, vec![Answer::Number(1.0f64.to_bits())]);
    assert_eq!(reply.pieces.len(), 1);
    let piece = &reply.pieces[0];
    assert_eq!(piece.sequence, Some(0));
    assert_eq!(piece.worker.as_deref(), Some("w2"));
    assert_eq!(piece.batch, Some(17));
    assert_eq!(piece.env_id.as_deref(), Some("e1"));
    assert_eq!(piece.order, Some(touchstone_client::Order::Serial));
    assert_eq!(piece.calls, 1);
    drop(client);
    server.join().unwrap();
}

#[test]
fn ask_returns_answers_in_request_order_across_frames_and_shapes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = {
        let l2 = listener.try_clone().unwrap();
        let server = thread::spawn(move || serve(l2));
        let client = client_for(&listener);
        std::mem::forget(server);
        client
    };
    let mut rows: Vec<Vec<Arg>> = Vec::new();
    for i in 0..9000u64 {
        rows.push(vec![Arg::number_bits(0x3ff0000000000000 + i)]);
        if i % 1000 == 0 {
            rows.push(vec![Arg::Text(format!("t{i}"))]);
        }
    }
    let reply = client.ask("ID", rows.clone()).expect("answered");
    assert_eq!(reply.rows.len(), rows.len());
    for (row, answer) in rows.iter().zip(&reply.rows) {
        match (&row[0], answer) {
            (Arg::Number(bits), Answer::Number(got)) => assert_eq!(bits, got),
            (Arg::Text(sent), Answer::Text(got)) => assert_eq!(sent, got),
            other => panic!("unexpected pair {other:?}"),
        }
    }
    assert_eq!(reply.env_id.as_deref(), Some("e1"));
    assert_eq!(reply.env.as_ref().unwrap()["build"], json!("7"));
    assert_eq!(reply.env_by_row.len(), rows.len());
    assert!(reply.env_by_row.iter().all(|e| e.as_deref() == Some("e1")));
    assert_eq!(reply.worker_calls.get("w1"), Some(&rows.len()));
    assert_eq!(reply.envs.get("e1").unwrap()["build"], json!("7"));
}

#[test]
fn a_refusal_comes_back_as_a_service_error_and_many_requests_run_together() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let l2 = listener.try_clone().unwrap();
    thread::spawn(move || serve(l2));
    let client = client_for(&listener);
    let replies = client.ask_many(vec![
        Request::new("ID", vec![vec![Arg::number(1.0)]]),
        Request::new("NO", vec![vec![Arg::number(2.0)]]),
        Request::new("ID", vec![vec![Arg::number(3.0)], vec![Arg::number(4.0)]]),
    ]);
    assert_eq!(
        replies[0].as_ref().unwrap().rows,
        [Answer::Number(1.0f64.to_bits())]
    );
    assert!(matches!(&replies[1], Err(Error::Service { code, .. }) if code == "refused"));
    assert_eq!(replies[2].as_ref().unwrap().rows.len(), 2);
}

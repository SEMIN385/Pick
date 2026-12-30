use peek_proto::*;
#[test]
fn wire() {
    let sid = sid().unwrap();
    assert!(sid.starts_with("S-1-"));
    assert_eq!(
        names("unit").unwrap().0,
        format!(r"\\.\pipe\QuickLook.App.Pipe.{sid}.unit")
    );
    let sample=std::env::temp_dir().join(r"samples\空 格.psd");
    let path=sample.to_str().unwrap();
    for command in ["Switch", "Toggle"] {
        assert_eq!(
            parse(&format!(
                "\u{feff}QuickLook.App.PipeMessages.{command}|{path}\r\n"
            )),
            Some((command == "Toggle", path.to_string()))
        );
    }
    for bad in [
        &format!("Switch|{path}"),
        r"QuickLook.App.PipeMessages.Switch|\\.\pipe\bad",
        &format!("QuickLook.App.PipeMessages.Switch|{path}|b"),
    ] {
        assert_eq!(parse(bad), None)
    }
    let s = line(&DaemonToViewer::OpenOrSwitch {
        request_id: u64::MAX,
        path: path.into(),
        dark: true,
    });
    assert_eq!(s.lines().count(), 1);
    assert!(matches!(
        serde_json::from_str(&s),
        Ok(DaemonToViewer::OpenOrSwitch {
            request_id: u64::MAX,
            ..
        })
    ));
}

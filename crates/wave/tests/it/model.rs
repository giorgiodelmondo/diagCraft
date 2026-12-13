//! Parsing, serialisation, edges, wave cells.

use crate::{parsed, read_data};
use diagcraft_wave::{
    JsonValue, WaveEdgeShape, WaveSignal, encode_wave, expand_wave, format_edge, parse_edge, parse_relaxed_json,
    parse_wave_json, to_wave_json, wave_lane_paths,
};

#[test]
fn parse_strict() {
    let d = parsed(
        r#"{"signal": [{"name": "clk", "wave": "p.....", "period": 2, "phase": 0.5},
                       {"name": "bus", "wave": "x.34.x", "data": ["A", "B"], "node": "..a.b."},
                       {}],
            "edge": ["a~>b setup"], "config": {"hscale": 2}}"#,
    );
    assert_eq!(d.signal.len(), 3);
    let s0 = d.signal[0].as_signal().unwrap();
    assert_eq!(s0.name, "clk");
    assert_eq!(s0.period_or_1(), 2.0);
    assert_eq!(s0.phase_or_0(), 0.5);
    let s1 = d.signal[1].as_signal().unwrap();
    assert_eq!(s1.data, ["A", "B"]);
    assert_eq!(s1.node, "..a.b.");
    assert!(d.signal[2].as_signal().unwrap().is_spacer());
    assert_eq!(d.edge, ["a~>b setup"]);
    assert_eq!(d.hscale(), 2.0);
}

#[test]
fn parse_relaxed() {
    let text = r#"wavedrom = { signal: [
        // a comment
        { name: 'clk', wave: 'p.Pn', },
        { name: "data", wave: '=.=.', data: 'head body', },  /* block */
        ['grp', { name: 'x', wave: '01', }, ],
      ],
      config: { hscale: 1.5, skin: 'narrow', },
      head: { text: 'Title', tick: 0, },
    };"#;
    let d = parse_wave_json(text).unwrap();
    assert_eq!(d.signal.len(), 3);
    assert_eq!(d.signal[0].as_signal().unwrap().wave, "p.Pn");
    let s1 = d.signal[1].as_signal().unwrap();
    assert_eq!(s1.data, ["head", "body"]);
    assert!(s1.data_as_string);
    assert!(d.signal[2].is_group());
    assert_eq!(d.signal[2].label(), "grp");
    assert_eq!(d.config.skin, "narrow");
    assert_eq!(d.hscale(), 1.5);
    assert_eq!(d.head.text, "Title");
    assert_eq!(d.head.tick, Some(0.0));
    // the string form of data survives serialisation
    assert!(to_wave_json(&d).contains("\"data\": \"head body\""));
}

#[test]
fn parse_errors() {
    let err = parse_wave_json("{ signal: [\n  { name: 'a' wave: '01' }\n] }").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.column > 10);
    assert!(!err.message.is_empty());
    assert_eq!(err.to_string(), format!("Line 2, column {}: {}", err.column, err.message));
    // the offset points at the same character (for the source editor)
    let text = "{ signal: [\n  { name: 'a' wave: '01' }\n] }";
    let off = err.offset.unwrap();
    assert_eq!(text.chars().nth(off), Some('w'));
    assert!(parse_wave_json("{ signal: [ { name: 'a }").is_err());
    assert!(parse_wave_json("[1, 2]").is_err());
    let e = parse_wave_json("{ signal: 3 }").unwrap_err();
    assert_eq!(e.line, 0);
    assert_eq!(e.to_string(), "\"signal\" must be an array");
}

#[test]
fn relaxed_json_details() {
    let v =
        parse_relaxed_json("{a: 0x1F, b: -0x10, c: [1,,2,], d: 'it\\'s', e: `multi\nline`, 'f': null, 3: x}").unwrap();
    let o = v.as_object().unwrap();
    assert_eq!(o["a"], JsonValue::Number(31.0));
    assert_eq!(o["b"], JsonValue::Number(-16.0));
    assert_eq!(o["c"], JsonValue::Array(vec![1.0.into(), JsonValue::Null, 2.0.into()]));
    assert_eq!(o["d"], JsonValue::from("it's"));
    assert_eq!(o["e"], JsonValue::from("multi\nline"));
    assert_eq!(o["f"], JsonValue::Null);
    assert_eq!(o["3"], JsonValue::from("x"));
    // trailing markup and JavaScript are tolerated, other text is not
    assert!(parse_relaxed_json("<script>{a: 1}</script>").is_ok());
    assert!(parse_relaxed_json("({a: 1});").is_ok()); // '(' is junk before '{', ');' trailing JavaScript
    assert!(parse_relaxed_json("{a: 1}; b").is_err());
    let e = parse_relaxed_json("{a: 'x\n'}").unwrap_err();
    assert_eq!((e.line, e.message.as_str()), (1, "unterminated string"));
}

#[test]
fn groups_and_captions() {
    let d = parsed(
        "{ signal: [ ['Master', ['ctrl', {name:'write', wave:'01.0'}, {name:'read', wave:'0...'}], \
         {name:'addr', wave:'x3.x', data:'A1'}], [{name:'nolabel', wave:'1'}] ], \
         head: {text: ['tspan', {class:'h3'}, 'Bold title'], tick: 2, every: 2}, foot: {text: 'f', tock: 9} }",
    );
    assert_eq!(d.signal.len(), 2);
    let master = &d.signal[0];
    assert!(master.is_group());
    assert_eq!(master.children().len(), 2);
    assert!(master.children()[0].is_group());
    assert_eq!(master.children()[0].label(), "ctrl");
    assert!(!d.signal[1].as_group().unwrap().has_label);
    assert_eq!(d.head.text, "Bold title");
    assert!(d.head.raw_text.as_ref().is_some_and(JsonValue::is_array));
    assert_eq!(d.head.every, Some(2.0));
    assert_eq!(d.foot.tock, Some(9.0));
    let paths = wave_lane_paths(&d);
    assert_eq!(paths.len(), 4);
    assert_eq!(paths[1], [0, 0, 1]);
    // the round trip keeps the JsonML caption and the unlabelled group
    assert_eq!(parsed(&to_wave_json(&d)), d);
}

#[test]
fn unknown_keys_preserved() {
    let d = parsed(
        "{ signal: [ {name:'a', wave:'01', future:{x:1}, skew: 0.2} ], config: {hscale:1, fontsize: 12}, \
         head: {text:'t', style:'x'}, reg: [1,2], assign: [['out', 'in']] }",
    );
    assert_eq!(d.signal[0].as_signal().unwrap().extra["skew"], JsonValue::Number(0.2));
    assert!(d.extra.contains_key("reg"));
    assert!(d.config.extra.contains_key("fontsize"));
    assert!(d.head.extra.contains_key("style"));
    assert_eq!(parsed(&to_wave_json(&d)), d);
    let text = to_wave_json(&d);
    assert!(text.contains("\"future\": {\"x\":1}"), "{text}");
    assert!(text.contains("\"assign\": [[\"out\", \"in\"]]"), "{text}");
    assert!(text.contains("\"reg\": [1, 2]"), "{text}");
}

#[test]
fn canonical_round_trip() {
    let canonical = r##"{
  "signal": [
    { "name": "clk", "wave": "p......." },
    { "name": "data", "wave": "x.3.4.x.", "data": ["D0", "D1"], "node": "..a...b." },
    {},
    ["group",
      { "name": "en", "wave": "0.1...0.", "period": 1, "phase": 0.5 }
    ]
  ],
  "edge": ["a<->b tPW"],
  "config": { "hscale": 2 },
  "head": { "text": "Title", "tick": 0 },
  "markers": [{ "at": 3.5, "label": "T1" }],
  "regions": [{ "from": 2, "to": 4, "label": "burst", "color": "#ff0000" }]
}
"##;
    let d = parsed(canonical);
    assert_eq!(to_wave_json(&d), canonical);
    assert_eq!(d.markers.len(), 1);
    assert_eq!(d.regions[0].to, 4.0);
    // and the canonical text is strict JSON
    assert!(serde_json::from_str::<serde_json::Value>(canonical).is_ok());
}

#[test]
fn fixture_round_trip() {
    for name in ["spi_mode0.json", "i2c_start_stop.json", "wavedrom_tutorial.js"] {
        let d = parse_wave_json(&read_data(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!d.signal.is_empty());
        let canon = to_wave_json(&d);
        assert_eq!(parsed(&canon), d, "{name}");
        assert_eq!(to_wave_json(&parsed(&canon)), canon, "{name}");
    }
}

#[test]
fn edge_syntax() {
    let cases = [
        ("a~>b", WaveEdgeShape::Spline, false, true, ""),
        ("a-~>b t1", WaveEdgeShape::SplineH0, false, true, "t1"),
        ("a<~>b", WaveEdgeShape::Spline, true, true, ""),
        ("a<->b tSU 2ns", WaveEdgeShape::Straight, true, true, "tSU 2ns"),
        ("a-|>b", WaveEdgeShape::Hv, false, true, ""),
        ("a|->b", WaveEdgeShape::Vh, false, true, ""),
        ("a-|-b", WaveEdgeShape::Hvh, false, false, ""),
        ("a+b 5ns", WaveEdgeShape::Bar, false, false, "5ns"),
        ("a-b", WaveEdgeShape::Straight, false, false, ""),
    ];
    for (text, shape, start, end, label) in cases {
        let e = parse_edge(text);
        assert!(e.valid, "{text}");
        assert_eq!((e.from, e.to), ('a', 'b'));
        assert_eq!(e.shape, shape, "{text}");
        assert_eq!((e.start_arrow, e.end_arrow), (start, end), "{text}");
        assert_eq!(e.label, label);
        assert_eq!(format_edge(&e), text);
    }
    assert!(!parse_edge("ab").valid);
}

#[test]
fn expand_encode() {
    let s =
        WaveSignal { wave: "x=.3|4x".into(), data: vec!["a".into(), "b".into(), "c".into()], ..WaveSignal::default() };
    let cells = expand_wave(&s);
    assert_eq!(cells.len(), 7);
    assert_eq!(cells[2].v, '=');
    assert!(!cells[2].start);
    assert!(cells[4].gap);
    assert_eq!(cells[4].v, '3');
    assert_eq!(cells[5].label, "c");
    let mut back = WaveSignal::default();
    encode_wave(&cells, &mut back);
    assert_eq!(back.wave, s.wave);
    assert_eq!(back.data, s.data);
}

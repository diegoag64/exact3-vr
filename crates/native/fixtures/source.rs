use exact_game_asset::Kind;
use exact_game_asset_bake::{bake, Baked, Inputs, Memo, Named, Seeds};

pub fn fixture() -> Baked {
    let input = Inputs {
        root: "assets".into(),
        hz: 120,
        declared: vec![],
        files: vec![
            ("tin.glb".into(), include_bytes!("tin.glb").to_vec()),
            ("label.png".into(), include_bytes!("label.png").to_vec()),
            ("rail.png".into(), include_bytes!("rail.png").to_vec()),
        ],
        named: vec![Named {
            path: "tin.glb".into(),
            kind: Kind::Model,
            file: "fixture".into(),
            line: 1,
        }],
    };
    bake(&input, &Memo::default(), Seeds::default()).expect("bake native GLB")
}

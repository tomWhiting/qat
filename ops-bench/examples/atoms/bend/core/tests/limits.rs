#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Bounded invalid fixtures exercise both sides of the allocation limits."
)]
use one_path::{Id, Mode, Node, Path, Result, Style, Transform};

#[test]
fn bad_arguments() -> Result<()> {
    let p = Path::circle([0., 0.], 20., 0.)?;
    assert!(p.split(0).is_err());
    assert!(p.split(65537).is_err());
    assert!(p.cuts(&[0.6, 0.5]).is_err());
    assert!(p.cuts(&[f64::NAN]).is_err());
    assert!(p.cuts(&[-1.]).is_err());
    assert!(p.cuts(&[1.1]).is_err());
    assert!(p.trim(0.4, 0.1).is_err());
    assert!(p.trim(0., f64::INFINITY).is_err());
    assert!(p.between(&p, -0.1, Mode::Bend).is_err());
    assert!(p.flatten(1e17).is_err());
    assert!(p.length(-1.).is_err());
    assert!(p.along(1.2, 1.).is_err());
    assert!(p.along(0., 0.).is_err());
    assert!(p.clone().named(Id::Number(i64::MAX)).is_err());
    assert!(p.clone().named(Id::Text("a".repeat(4097))).is_err());
    assert!(
        p.clone()
            .ink(Style {
                width: -0.1,
                ..Style::default()
            })
            .is_err()
    );
    assert!(
        p.clone()
            .ink(Style {
                dash: vec![0., -1.],
                ..Style::default()
            })
            .is_err()
    );
    assert!(Path::join(&[]).is_err());
    assert!(Path::join(&[p, Path::point([300., 0.], 1.)?]).is_err());
    assert!(Path::point([0., 0.], -1.).is_err());
    assert!(Path::circle([0., 0.], -1., 0.).is_err());
    assert!(Path::rect([0., 0.], -1., 20., 0.).is_err());
    assert!(Path::arc([0., 0.], [1., 2.], 0., 1e8).is_err());
    assert!(Path::line([f64::NAN, 0.], [0., 0.]).is_err());
    assert!(Path::path(&[], true).is_err());
    assert!(Path::polygon(&[]).is_err());
    assert!(
        Node::group(
            vec![],
            Transform {
                opacity: 2.,
                ..Transform::default()
            }
        )
        .is_err()
    );
    Ok(())
}
#[test]
fn bounded_depth_and_work() -> Result<()> {
    let flat = Path::polyline(&[[0., 0.], [1., 0.], [0., 2.]])?;
    let mut p = flat.clone();
    for _ in 0..63 {
        p = p.trim(0.1, 0.8)?
    }
    assert!(p.trim(0., 0.5).is_err());
    assert!(p.split(2).is_err());
    assert_eq!(Path::load(p.save()?.as_bytes())?, p);
    let mut node = Node::from(flat.clone());
    for _ in 0..63 {
        node = Node::group(vec![node], Transform::default())?
    }
    assert!(Node::group(vec![node], Transform::default()).is_err());
    let mut shared = flat.clone();
    for _ in 0..15 {
        shared = shared.between(&shared, 0.5, Mode::Straight)?;
    }
    assert!(shared.between(&shared, 0.5, Mode::Straight).is_err());
    let mut deep = flat.clone();
    for _ in 0..64 {
        deep = deep
            .split(1)?
            .remove(0)
            .between(&flat, 1., Mode::Straight)?
    }
    assert!(deep.split(1).is_err());
    assert!(Path::load(&vec![0; 8 * 1024 * 1024 + 1]).is_err());
    Ok(())
}
#[test]
fn restored_nested_siblings() -> Result<()> {
    let p = Path::circle([9., 5.], 80., 90.)?.named(Id::Text("7".into()))?;
    let pieces = p.cuts(&[0., 0., 0.3, 0.3, 1.])?;
    let mut joined = Vec::new();
    for q in pieces {
        let mut restored = Vec::new();
        for r in q.cuts(&[0., 0.5, 0.5, 1.])? {
            restored.push(Path::load(r.save()?.as_bytes())?)
        }
        joined.push(Path::join(&restored)?);
    }
    assert_eq!(Path::join(&joined)?, p);
    Ok(())
}

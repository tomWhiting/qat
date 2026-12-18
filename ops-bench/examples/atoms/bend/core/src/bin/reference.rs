#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Fixed differential fixtures and one bounded input record at a time."
)]
//! Native side of the differential test. One bounded record per line.
use one_path::{Id, Mode, Node, Path, Result, Style, Transform};
use std::io::{self, BufRead, Read};
fn constructed() -> Result<Vec<Path>> {
    let rim = Path::circle([0., 0.], 40., 90.)?.named(Id::Number(7))?;
    let line = Path::line([-100., 0.], [100., 0.])?;
    let free = Path::path(
        &[[0., 0.], [15., -7.], [22., 7.], [28., 1.], [0., 0.]],
        true,
    )?;
    let mut nested = rim.cuts(&[0., 0.5, 0.5, 1.])?;
    nested[1] = Path::join(&nested[1].split(3)?)?;
    let seq = [
        Path::line([0., 0.], [1., 0.])?,
        Path::line([1., 0.], [1., 5.])?,
    ];
    let style = Style {
        width: 3.,
        offset: 1.,
        dash: vec![4., 2.],
        fill: Some("#fff".into()),
        stroke: Some("#ff0100".into()),
        scale_stroke: true,
        ..Style::default()
    };
    let styled = rim.clone().ink(style)?;
    let arc = Path::arc([1., 2.], [5., 5.], 190., -90.)?;
    let oval = Path::ellipse([1., 2.], [7., 4.], 0.)?;
    let polygon = Path::polygon(&[[1., 1.], [3., 1.], [3., 2.]])?;
    let bend = free.between(&oval, 0.37, Mode::Bend)?;
    let ps = vec![
        Path::point([7., 3.], 8.)?,
        line.clone(),
        Path::polyline(&[[0., 0.], [1., 0.], [1., 5.]])?,
        polygon,
        rim.clone(),
        oval,
        arc,
        Path::rect([0., 0.], 40., 20., 4.)?,
        free.clone(),
        rim.holes(&[Path::circle([0., 0.], 5., 0.)?])?,
        styled.clone(),
        rim.trim(0.1, 0.8)?,
        nested[2].clone(),
        Path::join(&nested)?,
        Path::join(&seq)?,
        rim.between(&line, 0.49, Mode::Bend)?,
        rim.between(&line, 0.49, Mode::Straight)?,
        bend.between(&free, 0.24, Mode::Straight)?,
        Path::circle([0., 0.], 1e-11, 90.)?,
        Path::line([0., 0.], [1e12, 1e13])?,
        styled.between(
            &rim.clone().ink(Style {
                stroke: Some("#0001ff".into()),
                ..Style::default()
            })?,
            0.5,
            Mode::Bend,
        )?,
        rim.cuts(&[0., 0.5, 0.5, 1.])?[1].split(3)?[2].clone(),
    ];
    Ok(ps)
}
fn emit(p: &Path) -> Result<()> {
    let mut samples = Vec::new();
    for t in [0., 0.125, 0.53, 1.] {
        let (a, d, angle) = p.along(t, 1.)?;
        samples.push([a[0], a[1], d[0], d[1], angle]);
    }
    let node = Node::group(
        vec![Node::from(p.clone())],
        Transform {
            scale: 2.,
            translate: [7., 5.],
            rotate: 35.,
            ..Transform::default()
        },
    )?;
    let bounds = node.bounds(true)?.ok_or("empty bounds")?;
    println!(
        r#"{{"path":{},"length":{},"along":{:?},"mesh":{:?},"bounds":{:?}}}"#,
        p.save()?,
        p.length(1.)?,
        samples,
        p.flatten(1.)?,
        bounds
    );
    Ok(())
}
fn main() -> Result<()> {
    for p in constructed()? {
        emit(&p)?
    }
    let mut reader = io::stdin().lock();
    loop {
        let mut line = Vec::new();
        if (&mut reader)
            .take(8 * 1024 * 1024 + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            break;
        }
        if !line.ends_with(b"\n") {
            return Err("oversized or incomplete input".into());
        }
        match Path::load(&line) {
            Ok(p) => emit(&p)?,
            Err(e) => println!("error {e}"),
        }
    }
    Ok(())
}

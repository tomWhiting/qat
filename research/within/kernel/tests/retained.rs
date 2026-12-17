use within_kernel::{
    Kernel, Shape,
    ink::{BLUE, Cell, Glyph, PAPER, TEXT},
};

#[test]
fn geometry_has_a_real_inside_and_outside() {
    let mut k = Kernel::default();
    let scene = k.begin(80, 20);
    scene.circle([10., 10.], 8., BLUE);
    scene.rect(22., 38., 2., 18., TEXT);
    scene.push(Shape::Triangle([[42., 18.], [50., 2.], [58., 18.]]), TEXT);
    scene.push(Shape::Line([62., 2.], [78., 18.], 1.5), BLUE);
    k.finish(&[]);
    let filled = |x: usize, y: usize| k.pixels()[y * 80 + x] != PAPER;
    for x in [10, 30, 50, 70] {
        assert!(filled(x, 10));
    }
    assert!(!filled(2, 2));
    assert!(filled(22, 2));
    assert!(!filled(42, 2));
    assert!(!filled(70, 5));
    assert!(!filled(79, 19));
}

#[test]
fn moving_and_removing_overlapping_marks_matches_clean_plane() {
    let mut k = Kernel::default();
    let mut reference = Kernel::default();
    let mask = [255, 0, 255, 100, 0, 255, 255, 255, 255];
    let atlas = [Glyph::cut(&mask, 3, 3., 1., 2., 2.)];
    for i in 0..192 {
        let w = if i < 96 { 60 } else { 56 };
        for kernel in [&mut k, &mut reference] {
            let s = kernel.begin(w, 42);
            let x = (i % 37) as f32 * 2. - 6.75;
            s.rect(1.5, 55., 3., 32.4, [45., 55., 70.]);
            s.push(Shape::Triangle([[4., 8.], [16.5, 34.], [50., 10.]]), TEXT);
            if i % 5 != 0 {
                s.circle([x, 17.], 6.2, BLUE);
            }
            s.glyph(
                0,
                Cell {
                    left: 17.,
                    right: 29.,
                    x: 16.,
                    y: 22.,
                    half: 2.,
                    size: 26.,
                    lift: (i / 12 % 5) as f32 / 4.,
                    share: Default::default(),
                    ink: BLUE,
                },
            );
            s.accent = Some((x, x + 8., 0.8));
            s.push(Shape::Line([-1., 40.], [57., -4.], 1.3), TEXT);
            kernel.finish(&atlas);
        }
        assert_eq!(k.pixels(), reference.pixels(), "frame {i}");
        reference.invalidate();
    }
}

#[test]
fn repeated_input_is_free_and_atlas_replacement_forces_redraw() {
    let mut k = Kernel::default();
    for (i, coverage) in [255, 255, 0, 0].into_iter().enumerate() {
        if i == 2 {
            k.invalidate();
        }
        let atlas = [Glyph::cut(&[coverage], 1, 1., 0., 0., 1.)];
        k.begin(12, 12).glyph(
            0,
            Cell {
                left: 1.,
                right: 9.,
                x: 1.,
                y: 1.,
                size: 8.,
                half: 2.,
                lift: 1.,
                share: Default::default(),
                ink: TEXT,
            },
        );
        k.finish(&atlas);
        assert_eq!(k.damage(), if i % 2 == 0 { [0, 0, 12, 12] } else { [0; 4] });
        assert_eq!(k.pixels()[26] == PAPER, i >= 2);
    }
}

#[test]
fn malformed_masks_are_empty_and_empty_surface_is_safe() {
    for (stride, em) in [(0, 1.), (2, 1.), (1, 0.), (1, f32::NAN)] {
        assert_eq!(Glyph::cut(&[255], stride, em, 0., 0., 1.).seam(false), None);
    }
    let mut k = Kernel::default();
    k.begin(0, 0).circle([0., 0.], 4., BLUE);
    k.finish(&[]);
    assert!(k.pixels().is_empty());
    assert_eq!(k.damage(), [0; 4]);
}

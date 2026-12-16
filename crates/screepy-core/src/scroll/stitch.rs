use image::{RgbImage, RgbaImage};

// ---- row features

struct Features {
    w: usize,
    h: usize,
    nb: usize,
    bw: usize,
    sum: Vec<i32>,
    flat: Vec<bool>,
}

fn luma(p: &[u8]) -> i32 {
    (i32::from(p[0]) * 77 + i32::from(p[1]) * 150 + i32::from(p[2]) * 29) >> 8
}

impl Features {
    fn of(img: &RgbaImage) -> Self {
        let w = img.width() as usize;
        let h = img.height() as usize;
        let nb = if w >= 256 {
            32
        } else if w >= 64 {
            w / 8
        } else {
            1
        };
        let bw = w / nb;
        let mut sum = vec![0; nb * h];
        let mut flat = vec![false; nb * h];
        let raw = img.as_raw();
        for y in 0..h {
            let row = &raw[y * w * 4..(y + 1) * w * 4];
            for j in 0..nb {
                let mut s = 0;
                let (mut lo, mut hi) = (255, 0);
                for x in j * bw..(j + 1) * bw {
                    let l = luma(&row[x * 4..x * 4 + 3]);
                    s += l;
                    lo = lo.min(l);
                    hi = hi.max(l);
                }
                sum[y * nb + j] = s;
                flat[y * nb + j] = hi - lo <= 6;
            }
        }
        Self {
            w,
            h,
            nb,
            bw,
            sum,
            flat,
        }
    }

    fn tol(&self) -> i32 {
        self.bw as i32 * 3
    }

    fn row_same(&self, ya: usize, b: &Features, yb: usize, tol: i32) -> bool {
        let sa = &self.sum[ya * self.nb..(ya + 1) * self.nb];
        let sb = &b.sum[yb * b.nb..(yb + 1) * b.nb];
        let bad = sa
            .iter()
            .zip(sb)
            .filter(|(a, b)| (**a - **b).abs() > tol)
            .count();
        bad <= self.nb / 16
    }
}

// ---- matching

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Moved,
    Same,
    Up,
    Lost,
    Grow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub step: Step,
    pub d: i64,
    pub top: usize,
    pub bottom: usize,
}

impl Match {
    const fn new(step: Step) -> Self {
        Self {
            step,
            d: 0,
            top: 0,
            bottom: 0,
        }
    }
}

fn find(p: &Features, f: &Features) -> Match {
    let mut m = Match::new(Step::Lost);
    let (h, nb, tol) = (f.h, f.nb, f.tol());
    let mut t = 0;
    while t < h && p.row_same(t, f, t, tol) {
        t += 1;
    }
    if t == h {
        m.step = Step::Same;
        return m;
    }
    let mut b = 0;
    while b < h - t && p.row_same(h - 1 - b, f, h - 1 - b, tol) {
        b += 1;
    }
    m.top = t;
    m.bottom = b;
    let n = (h - t - b) as i64;
    if n < 16 {
        m.step = Step::Same;
        return m;
    }
    let minov = (n / 10).max(12);
    let (ti, hb) = (t as i64, (h - b) as i64);
    let mut best = i64::MIN;
    let (mut bestd, mut bestm, mut bestx) = (0i64, 0i64, 0i64);
    for d in -(n - minov)..=(n - minov) {
        let (r0, r1) = if d > 0 { (ti, hb - d) } else { (ti - d, hb) };
        let (mut mt, mut mx) = (0i64, 0i64);
        for r in r0..r1 {
            let fi = r as usize * nb;
            let pi = (r + d) as usize * nb;
            let sf = &f.sum[fi..fi + nb];
            let sp = &p.sum[pi..pi + nb];
            let ff = &f.flat[fi..fi + nb];
            let fp = &p.flat[pi..pi + nb];
            for j in 0..nb {
                if ff[j] && fp[j] {
                    continue;
                }
                if (sf[j] - sp[j]).abs() <= tol {
                    mt += 1;
                } else {
                    mx += 1;
                }
            }
        }
        let score = mt - 3 * mx;
        if score > best {
            best = score;
            bestd = d;
            bestm = mt;
            bestx = mx;
        }
    }
    if bestm < 2 * nb as i64 || bestm * 100 < (bestm + bestx) * 85 {
        return m;
    }
    m.d = bestd;
    m.step = match bestd.cmp(&0) {
        std::cmp::Ordering::Greater => Step::Moved,
        std::cmp::Ordering::Less => Step::Up,
        std::cmp::Ordering::Equal => Step::Same,
    };
    m
}

fn grown(p: &Features, f: &Features, top: usize) -> bool {
    let tol = f.tol();
    let (mut pinf, mut finf, mut gone) = (0i64, 0i64, 0i64);
    for i in top * f.nb..f.h * f.nb {
        finf += i64::from(!f.flat[i]);
        if !p.flat[i] {
            pinf += 1;
            gone += i64::from((f.sum[i] - p.sum[i]).abs() > tol);
        }
    }
    finf > pinf && gone * 10 <= pinf
}

// ---- sheet

#[derive(Default)]
pub struct Stitch {
    w: usize,
    h: usize,
    px: Vec<u8>,
    prev: Option<Features>,
    max: usize,
    full: bool,
    top: usize,
}

impl Stitch {
    pub fn new(max_height: u32) -> Self {
        Self {
            max: max_height as usize,
            ..Self::default()
        }
    }

    pub fn width(&self) -> u32 {
        self.w as u32
    }

    pub fn height(&self) -> u32 {
        self.h as u32
    }

    pub fn full(&self) -> bool {
        self.full
    }

    fn set_height(&mut self, h: usize) {
        self.h = h;
        self.px.truncate(h * self.w * 3);
    }

    fn append(&mut self, img: &RgbaImage, from: usize) {
        let w = img.width() as usize;
        let raw = img.as_raw();
        self.px.reserve((img.height() as usize - from) * w * 3);
        for px in raw[from * w * 4..].as_chunks::<4>().0 {
            self.px.extend_from_slice(&px[..3]);
        }
        self.h += img.height() as usize - from;
    }

    pub fn push(&mut self, img: &RgbaImage) -> Match {
        let f = Features::of(img);
        let Some(prev) = &self.prev else {
            self.w = f.w;
            self.set_height(0);
            self.append(img, 0);
            self.prev = Some(f);
            return Match::new(Step::Moved);
        };
        if f.w != prev.w || f.h != prev.h || f.h == 0 {
            return Match::new(Step::Lost);
        }
        let mut m = find(prev, &f);
        if m.step == Step::Lost
            && !self.full
            && self.h + self.top >= f.h
            && grown(prev, &f, self.top)
        {
            let top = self.top;
            self.set_height(self.h - (f.h - top));
            self.append(img, top);
            self.prev = Some(f);
            m.step = Step::Grow;
            return m;
        }
        if m.step != Step::Moved || self.full {
            return m;
        }
        let keep = self.h.saturating_sub(m.bottom);
        let add = (m.d as usize + m.bottom).min(f.h);
        if self.max > 0 && keep + add >= self.max {
            self.full = true;
        }
        self.top = m.top;
        self.set_height(keep);
        self.append(img, f.h - add);
        if self.max > 0 && self.h > self.max {
            self.set_height(self.max);
        }
        self.prev = Some(f);
        m
    }

    pub fn preview(&self) -> Option<RgbaImage> {
        if self.w == 0 || self.h == 0 {
            return None;
        }
        let pw = self.w.min(200);
        let ph = self.h * pw / self.w;
        let show = ph.min(pw * 2);
        if show < 1 {
            return None;
        }
        let mut out = RgbaImage::new(pw as u32, show as u32);
        for y in 0..show {
            let sy = ((ph - show + y) * self.w / pw).min(self.h - 1);
            for x in 0..pw {
                let sx = x * self.w / pw;
                let i = (sy * self.w + sx) * 3;
                out.put_pixel(
                    x as u32,
                    y as u32,
                    image::Rgba([self.px[i], self.px[i + 1], self.px[i + 2], 255]),
                );
            }
        }
        Some(out)
    }

    pub fn into_image(self) -> Option<RgbImage> {
        if self.h == 0 {
            return None;
        }
        RgbImage::from_raw(self.w as u32, self.h as u32, self.px)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 400;
    const VH: u32 = 300;
    const HEADER: u32 = 40;
    const FOOTER: u32 = 30;
    const BAR: u32 = 12;

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    fn page(h: u32, seed: u64) -> RgbaImage {
        let mut rng = Rng(seed);
        let mut img = RgbaImage::from_pixel(W, h, image::Rgba([246, 244, 238, 255]));
        let mut y = 0;
        while y < h {
            let line = 8 + rng.below(14) as u32;
            let gap = 2 + rng.below(10) as u32;
            let mut x = 4 + rng.below(20) as u32;
            while x < W - 30 {
                let word = 6 + rng.below(50) as u32;
                let ink = rng.below(120) as u8;
                for yy in y..(y + line).min(h) {
                    for xx in x..(x + word).min(W) {
                        let n = rng.below(40) as u8;
                        img.put_pixel(xx, yy, image::Rgba([ink + n, ink, ink + n / 2, 255]));
                    }
                }
                x += word + 4 + rng.below(16) as u32;
            }
            y += line + gap;
        }
        img
    }

    fn band(seed: u64, h: u32) -> RgbaImage {
        let mut rng = Rng(seed);
        RgbaImage::from_fn(W, h, |_, _| {
            let v = 40 + rng.below(60) as u8;
            image::Rgba([v, v / 2, 90, 255])
        })
    }

    struct Viewport {
        page: RgbaImage,
        header: Option<RgbaImage>,
        footer: Option<RgbaImage>,
        scrollbar: bool,
    }

    impl Viewport {
        fn frame(&self, s: u32) -> RgbaImage {
            let mut f = image::imageops::crop_imm(&self.page, 0, s, W, VH).to_image();
            if let Some(hd) = &self.header {
                image::imageops::replace(&mut f, hd, 0, 0);
            }
            if let Some(ft) = &self.footer {
                image::imageops::replace(&mut f, ft, 0, i64::from(VH - FOOTER));
            }
            if self.scrollbar {
                let thumb = s * VH / self.page.height();
                for y in 0..VH {
                    let on = y >= thumb && y < thumb + 40;
                    for x in W - BAR..W {
                        let v = if on { 120 } else { 225 };
                        f.put_pixel(x, y, image::Rgba([v, v, v, 255]));
                    }
                }
            }
            f
        }

        fn expected(&self, first: u32, last: u32) -> RgbaImage {
            let h = VH + last - first;
            let mut out = image::imageops::crop_imm(&self.page, 0, first, W, h).to_image();
            if let Some(hd) = &self.header {
                image::imageops::replace(&mut out, hd, 0, 0);
            }
            if let Some(ft) = &self.footer {
                image::imageops::replace(&mut out, ft, 0, i64::from(h - FOOTER));
            }
            out
        }
    }

    fn run(v: &Viewport, steps: &[u32]) -> (Stitch, Vec<Step>) {
        let mut st = Stitch::new(0);
        let kinds = steps.iter().map(|&s| st.push(&v.frame(s)).step).collect();
        (st, kinds)
    }

    fn assert_same(st: Stitch, want: &RgbaImage, skip_bar: bool) {
        let got = st.into_image().expect("sheet");
        assert_eq!((got.width(), got.height()), (want.width(), want.height()));
        let cols = if skip_bar { W - BAR } else { W };
        for y in 0..got.height() {
            for x in 0..cols {
                let g = got.get_pixel(x, y).0;
                let w = want.get_pixel(x, y).0;
                assert_eq!(g, [w[0], w[1], w[2]], "pixel {x},{y}");
            }
        }
    }

    fn plain(seed: u64) -> Viewport {
        Viewport {
            page: page(3000, seed),
            header: None,
            footer: None,
            scrollbar: false,
        }
    }

    #[test]
    fn steady_scroll_rebuilds_the_page() {
        let v = plain(7);
        let steps: Vec<u32> = (0..12).map(|i| i * 120).collect();
        let (st, kinds) = run(&v, &steps);
        assert!(kinds[1..].iter().all(|k| *k == Step::Moved), "{kinds:?}");
        assert_same(st, &v.expected(0, 11 * 120), false);
    }

    #[test]
    fn sticky_header_footer_and_scrollbar() {
        let v = Viewport {
            page: page(3000, 11),
            header: Some(band(3, HEADER)),
            footer: Some(band(5, FOOTER)),
            scrollbar: true,
        };
        let steps = [0, 90, 170, 260, 330, 420, 500];
        let (st, kinds) = run(&v, &steps);
        assert!(kinds[1..].iter().all(|k| *k == Step::Moved), "{kinds:?}");
        assert_same(st, &v.expected(0, 500), true);
    }

    #[test]
    fn messy_steps_with_pauses_and_scrolling_back() {
        let v = Viewport {
            page: page(3000, 23),
            header: Some(band(9, HEADER)),
            footer: None,
            scrollbar: false,
        };
        let steps = [0, 37, 37, 150, 140, 151, 260, 260, 255, 380, 381, 500];
        let (st, kinds) = run(&v, &steps);
        assert_eq!(kinds[2], Step::Same);
        assert_eq!(kinds[4], Step::Up);
        assert_eq!(kinds[8], Step::Up);
        assert_same(st, &v.expected(0, 500), false);
    }

    #[test]
    fn small_steps() {
        let v = plain(31);
        let steps: Vec<u32> = [0, 1, 3, 4, 6, 9, 10, 14, 15, 17].to_vec();
        let (st, _) = run(&v, &steps);
        assert_same(st, &v.expected(0, 17), false);
    }

    #[test]
    fn jump_without_overlap_is_skipped() {
        let v = plain(41);
        let steps = [0, 100, 1200, 1300, 220, 330];
        let (st, kinds) = run(&v, &steps);
        assert_eq!(kinds[2], Step::Lost);
        assert_eq!(kinds[3], Step::Lost);
        assert_eq!(kinds[4], Step::Moved);
        assert_same(st, &v.expected(0, 330), false);
    }

    #[test]
    fn content_growing_in_place() {
        let full = page(VH, 53);
        let mut partial = full.clone();
        for y in 150..VH {
            for x in 0..W {
                partial.put_pixel(x, y, image::Rgba([246, 244, 238, 255]));
            }
        }
        let mut st = Stitch::new(0);
        st.push(&partial);
        assert_eq!(st.push(&full).step, Step::Grow);
        assert_same(st, &full, false);
    }

    #[test]
    fn max_height_stops_growing() {
        let v = plain(61);
        let mut st = Stitch::new(700);
        for s in (0..20).map(|i| i * 100) {
            st.push(&v.frame(s));
            if st.full() {
                break;
            }
        }
        assert!(st.full());
        assert_eq!(st.height(), 700);
        let want = v.expected(0, 400);
        let cut = image::imageops::crop_imm(&want, 0, 0, W, 700).to_image();
        assert_same(st, &cut, false);
    }

    #[test]
    fn size_change_is_lost_and_preview_shows_the_bottom() {
        let v = plain(71);
        let mut st = Stitch::new(0);
        st.push(&v.frame(0));
        let other = RgbaImage::new(W, VH - 1);
        assert_eq!(st.push(&other).step, Step::Lost);
        for s in [200, 400, 600] {
            st.push(&v.frame(s));
        }
        let p = st.preview().expect("preview");
        assert_eq!((p.width(), p.height()), (200, 400));
        let want = v.page.get_pixel(398, 898).0;
        assert_eq!(p.get_pixel(199, 399).0, want);
    }
}

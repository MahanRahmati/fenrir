use gpui::Rgba;

pub const FG: Rgba = from_hex(0xffffff);

const fn from_hex(hex: u32) -> Rgba {
  let [_, r, g, b] = hex.to_be_bytes();
  return Rgba {
    r: r as f32 / 255.0,
    g: g as f32 / 255.0,
    b: b as f32 / 255.0,
    a: 1.0,
  };
}

# iqleb-image

The image reader and writer of [Iqleb](https://github.com/Iqleb/Iqleb): it
decodes and encodes PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO and
ICNS, reads the composite of Photoshop files and the embedded preview of camera
RAW files, and renders static SVG, with size limits checked before pixels are
decoded. It opens no network connection.

> This crate is a preview. It is a separate crate that `iqleb-core` depends on.
> Nothing in it is stable before 1.0, and its public surface was not reviewed
> for outside callers. Convert images through `iqleb-core` instead of
> depending on it directly, and pin the exact version if you do.

MIT licensed. `src/srgb.icc` is an sRGB color profile made with `moxcms`
0.8.1; its own copyright tag reads "Public Domain".

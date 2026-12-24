//! CPU-side premultiplied mipmap generation for GPU atlas cells.

/// Number of mip levels inside an atlas cell of `cell_size × cell_size` texels.
///
/// Stops at 1×1 per cell so neighboring atlas slots never merge into the same texel.
pub(super) const fn tier_mip_level_count(cell_size: u32) -> u32 {
    cell_size.trailing_zeros() + 1
}

/// Total RGBA8 byte size of a square texture and its `mip_level_count` mip chain.
pub(super) fn mip_chain_bytes(base_size: u32, mip_level_count: u32) -> usize {
    (0..mip_level_count)
        .map(|level| {
            let dim = (base_size >> level).max(1) as usize;
            dim * dim * 4
        })
        .sum()
}

/// Upload a padded `cell_size × cell_size` cell and all its per-cell mip levels.
pub(super) fn upload_cell_mip_chain(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    origin: (u32, u32, u32),
    cell_size: u32,
    mip_level_count: u32,
    base_rgba: &[u8],
) {
    write_cell_mip(queue, texture, 0, origin, cell_size, base_rgba);
    for (offset, (mip_dim, mip_rgba)) in generate_mip_levels(base_rgba, cell_size, mip_level_count)
        .into_iter()
        .enumerate()
    {
        let level = offset as u32 + 1;
        let mip_origin = (origin.0 >> level, origin.1 >> level, origin.2);
        write_cell_mip(queue, texture, level, mip_origin, mip_dim, &mip_rgba);
    }
}

fn write_cell_mip(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mip_level: u32,
    origin: (u32, u32, u32),
    dim: u32,
    rgba: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level,
            origin: wgpu::Origin3d {
                x: origin.0,
                y: origin.1,
                z: origin.2,
            },
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(dim * 4),
            rows_per_image: Some(dim),
        },
        wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: 1,
        },
    );
}

fn to_premultiplied(base_rgba: &[u8], cell_size: u32) -> Vec<[f32; 4]> {
    let texels = (cell_size * cell_size) as usize;
    let mut premultiplied = Vec::with_capacity(texels);
    for px in base_rgba.chunks_exact(4).take(texels) {
        let a = f32::from(px[3]) / 255.0;
        premultiplied.push([
            f32::from(px[0]) / 255.0 * a,
            f32::from(px[1]) / 255.0 * a,
            f32::from(px[2]) / 255.0 * a,
            a,
        ]);
    }
    premultiplied.resize(texels, [0.0; 4]);
    premultiplied
}

fn downsample_premultiplied_2x2(prev: &[[f32; 4]], prev_dim: u32) -> Vec<[f32; 4]> {
    let next_dim = (prev_dim / 2).max(1) as usize;
    let stride = prev_dim as usize;
    let mut next = Vec::with_capacity(next_dim * next_dim);
    for y in 0..next_dim {
        let row0 = (y * 2) * stride;
        let row1 = row0 + stride;
        for x in 0..next_dim {
            let col = x * 2;
            let p00 = prev[row0 + col];
            let p10 = prev[row0 + col + 1];
            let p01 = prev[row1 + col];
            let p11 = prev[row1 + col + 1];
            next.push([
                0.25 * (p00[0] + p10[0] + p01[0] + p11[0]),
                0.25 * (p00[1] + p10[1] + p01[1] + p11[1]),
                0.25 * (p00[2] + p10[2] + p01[2] + p11[2]),
                0.25 * (p00[3] + p10[3] + p01[3] + p11[3]),
            ]);
        }
    }
    next
}

fn encode_premultiplied(texels: &[[f32; 4]]) -> Vec<u8> {
    texels
        .iter()
        .flatten()
        .map(|value| (value * 255.0).round() as u8)
        .collect()
}

/// Generate mip levels `1..mip_level_count` for a `cell_size × cell_size` RGBA buffer.
///
/// Keep RGB premultiplied in the generated levels so both box and GPU filtering
/// weight colors by coverage. The averages are of display values. Level 0 retains the original straight-alpha upload.
pub(super) fn generate_mip_levels(
    base_rgba: &[u8],
    cell_size: u32,
    mip_level_count: u32,
) -> Vec<(u32, Vec<u8>)> {
    if mip_level_count <= 1 || cell_size < 2 {
        return Vec::new();
    }
    let mut prev = to_premultiplied(base_rgba, cell_size);
    let mut prev_dim = cell_size;
    let mut levels = Vec::with_capacity(mip_level_count as usize - 1);
    for _ in 1..mip_level_count {
        if prev_dim < 2 {
            break;
        }
        let next = downsample_premultiplied_2x2(&prev, prev_dim);
        prev_dim /= 2;
        levels.push((prev_dim, encode_premultiplied(&next)));
        prev = next;
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_mip_level_counts_stop_at_one_texel_per_cell() {
        let counts: Vec<u32> = [64, 128, 256, 512, 2048]
            .into_iter()
            .map(tier_mip_level_count)
            .collect();
        assert_eq!(counts, vec![7, 8, 9, 10, 12]);
    }

    #[test]
    fn mipmap_rgb_stays_premultiplied_for_gpu_filtering() {
        let mut rgba = vec![0u8; 4 * 4 * 4];
        rgba[0..4].copy_from_slice(&[255, 255, 255, 255]);

        let mips = generate_mip_levels(&rgba, 4, tier_mip_level_count(4));
        assert_eq!(mips.len(), 2);
        let (dim1, mip1) = &mips[0];
        assert_eq!(*dim1, 2);
        assert_eq!(&mip1[0..4], &[64, 64, 64, 64]);
        assert_eq!(&mip1[4..8], &[0, 0, 0, 0]);
    }

    #[test]
    fn constant_colour_roundtrips_across_all_mips() {
        let texel = [51u8, 102, 153, 255];
        let rgba = texel.repeat(8 * 8);

        let mips = generate_mip_levels(&rgba, 8, tier_mip_level_count(8));
        assert_eq!(mips.len(), 3);
        for (level_offset, (dim, data)) in mips.iter().enumerate() {
            assert_eq!(*dim, 4 >> level_offset);
            for chunk in data.chunks_exact(4) {
                for ch in 0..4 {
                    assert!(
                        chunk[ch].abs_diff(texel[ch]) <= 1,
                        "mip {}: channel {ch} drifted to {:?}",
                        level_offset + 1,
                        chunk
                    );
                }
            }
        }
    }
}

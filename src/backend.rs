use crate::{native, render};
use render::{Backend, BackendError, Frame, Options, Primitive, Tile};
/// Native Bevy plugin: Cesium Native for live sources, Rust for prepared packages.
/// Use its builder methods to configure
/// detail, retention and the initial loading wait before adding it to your app.
pub type CesiumPlugin = render::TilesPlugin<NativeBackend>;
pub enum NativeBackend {
    Native(native::Session),
    Prepared(Box<crate::browser::BrowserBackend>),
}
impl Backend for NativeBackend {
    fn open(source: &render::CesiumSource, options: Options) -> Result<Self, BackendError> {
        if matches!(source, render::CesiumSource::Prepared { .. }) {
            return crate::browser::BrowserBackend::open(
                source,
                Options {
                    lod_retention_margin: 0.0,
                    ..options
                },
            )
            .map(|backend| Self::Prepared(Box::new(backend)));
        }
        let mut session = match source {
            render::CesiumSource::Prepared { .. } => unreachable!("prepared source handled above"),
            render::CesiumSource::Url(url) => native::Session::open_url(url),
            render::CesiumSource::Terrain { url, imagery: None } => native::Session::open_url(url),
            render::CesiumSource::Terrain {
                imagery: Some(_), ..
            } => {
                return Err(BackendError(
                    "Raster overlays are not exposed by the Native bridge",
                ));
            }
            render::CesiumSource::IonTerrain {
                asset_id,
                imagery_asset_id,
                access_token,
            } => native::Session::open_ion_with_imagery(*asset_id, *imagery_asset_id, access_token),
            render::CesiumSource::Ion {
                asset_id,
                access_token,
            } => native::Session::open_ion(*asset_id, access_token),
        }
        .map_err(|_| BackendError("Could not open tileset"))?;
        session
            .configure(
                options.maximum_screen_error,
                options.unused_cache_bytes as u64,
            )
            .map_err(|_| BackendError("Invalid streaming options"))?;
        session
            .configure_retention(options.lod_retention_margin)
            .map_err(|_| BackendError("Invalid LOD retention margin"))?;
        Ok(Self::Native(session))
    }
    fn set_render_ready(&mut self, ids: impl IntoIterator<Item = u64>) {
        if let Self::Prepared(backend) = self {
            backend.set_render_ready(ids);
        }
    }

    fn update(
        &mut self,
        views: &[render::CesiumView],
        seconds: f32,
    ) -> Result<Frame, BackendError> {
        let session = match self {
            Self::Prepared(backend) => return backend.update(views, seconds),
            Self::Native(session) => session,
        };
        let views: Vec<_> = views
            .iter()
            .map(|v| native::View {
                position: v.position,
                direction: v.direction,
                up: v.up,
                width: v.width,
                height: v.height,
                horizontal_fov: v.horizontal_fov,
                vertical_fov: v.vertical_fov,
            })
            .collect();
        let f = session
            .update(&views, seconds)
            .map_err(|_| BackendError("Could not update tileset"))?;
        Ok(Frame {
            loaded: f
                .loaded
                .into_iter()
                .map(|t| Tile {
                    id: t.id,
                    primitives: t
                        .primitives
                        .into_iter()
                        .map(|p| Primitive {
                            transform: p.transform,
                            positions: p.positions.as_chunks::<3>().0.to_vec(),
                            normals: p.normals.as_chunks::<3>().0.to_vec(),
                            uvs: p.uvs.as_chunks::<2>().0.to_vec(),
                            indices: p.indices,
                            base_color: p.base_color,
                            pixels: p.pixels,
                            width: p.width,
                            height: p.height,
                            double_sided: p.double_sided,
                            unlit: p.unlit,
                            metallic: p.metallic,
                            roughness: p.roughness,
                            emissive: p.emissive,
                            alpha_mode: p.alpha_mode,
                            alpha_cutoff: p.alpha_cutoff,
                        })
                        .collect(),
                })
                .collect(),
            visible: f.visible,
            removed: f.removed,
            credits: f.credits,
            pending: f.pending,
            retained_tiles: f.retained_tiles as usize,
            selection_complete: f.selection_complete,
            load_failed: f.load_failed,
            error: None,
        })
    }
}

//! Captura en scRGB solo donde Windows tiene HDR activo. Tanto el comparador como el
//! codificador y las fotos siguen recibiendo BGRA de ocho bits.
use windows::core::Result;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows_capture::monitor::Monitor;
use windows_capture::settings::ColorFormat;

// DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2 (Windows 11 24H2). windows 0.62 solo
// trae la primera version, que no distingue HDR de la gestion de color de SDR.
#[repr(C)]
#[derive(Default)]
struct Color2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: u32,
    bits: u32,
    modo: u32,
}

/// Se consulta al empezar cada captura: el usuario puede cambiar HDR o el brillo
/// de SDR sin cambiar de monitor. Si Windows no responde se mantiene la via de siempre.
pub(crate) fn blanco_hdr(monitor: &Monitor) -> Option<f32> {
    let nombre = monitor.device_name().ok()?;
    let (mut n, mut m) = (0, 0);
    let flags = QDC_ONLY_ACTIVE_PATHS;
    unsafe {
        GetDisplayConfigBufferSizes(flags, &mut n, &mut m)
            .ok()
            .ok()?
    };
    let mut rutas = vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize];
    let mut modos = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
    unsafe {
        QueryDisplayConfig(
            flags,
            &mut n,
            rutas.as_mut_ptr(),
            &mut m,
            modos.as_mut_ptr(),
            None,
        )
        .ok()
        .ok()?;
    }
    for ruta in &rutas[..n as usize] {
        let mut fuente = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        fuente.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of_val(&fuente) as u32,
            adapterId: ruta.sourceInfo.adapterId,
            id: ruta.sourceInfo.id,
        };
        if unsafe { DisplayConfigGetDeviceInfo(&raw mut fuente.header) } != 0
            || !fuente
                .viewGdiDeviceName
                .iter()
                .copied()
                .take_while(|&c| c != 0)
                .eq(nombre.encode_utf16())
        {
            continue;
        }
        let cabecera = |tipo, tam: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: tipo,
            size: tam as u32,
            adapterId: ruta.targetInfo.adapterId,
            id: ruta.targetInfo.id,
        };
        let mut color = Color2::default();
        color.header = cabecera(DISPLAYCONFIG_DEVICE_INFO_TYPE(15), size_of_val(&color));
        let hdr = if unsafe { DisplayConfigGetDeviceInfo(&raw mut color.header) } == 0 {
            color.modo == 2 // DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR
        } else {
            let mut viejo = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
            viejo.header = cabecera(
                DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                size_of_val(&viejo),
            );
            unsafe {
                DisplayConfigGetDeviceInfo(&raw mut viejo.header) == 0
                    && viejo.Anonymous.value & 2 != 0
            }
        };
        if !hdr {
            return None;
        }
        let mut nivel = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
        nivel.header = cabecera(
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            size_of_val(&nivel),
        );
        // Windows expresa el blanco en milesimas de 80 nits.
        return (unsafe { DisplayConfigGetDeviceInfo(&raw mut nivel.header) } == 0
            && nivel.SDRWhiteLevel > 0)
            .then_some(nivel.SDRWhiteLevel as f32 / 1000.0);
    }
    None
}

pub(crate) fn formato(blanco: Option<f32>) -> ColorFormat {
    if blanco.is_some() {
        ColorFormat::Rgba16F
    } else {
        ColorFormat::Bgra8
    }
}

/// Una textura por recorte, reutilizada mientras no cambie de medida.
pub(crate) struct Conversor {
    pub medida: (u32, u32),
    salida: ID3D11Texture2D,
    destino: ID3D11RenderTargetView,
    vertices: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    parametros: ID3D11Buffer,
}

impl Conversor {
    pub fn nuevo(
        d: &ID3D11Device,
        medida: (u32, u32),
        esquina: (u32, u32),
        blanco: f32,
    ) -> Result<Self> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: medida.0,
            Height: medida.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let constantes = [blanco.to_bits(), esquina.0, esquina.1, 0];
        let buffer = D3D11_BUFFER_DESC {
            ByteWidth: size_of_val(&constantes) as u32,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let datos = D3D11_SUBRESOURCE_DATA {
            pSysMem: constantes.as_ptr().cast(),
            ..Default::default()
        };
        let (mut textura, mut destino, mut vertices, mut pixel, mut parametros) =
            (None, None, None, None, None);
        unsafe {
            d.CreateTexture2D(&desc, None, Some(&mut textura))?;
            let salida = textura.ok_or(E_FAIL)?;
            d.CreateRenderTargetView(&salida, None, Some(&mut destino))?;
            d.CreateVertexShader(include_bytes!("hdr_vs.cso"), None, Some(&mut vertices))?;
            d.CreatePixelShader(include_bytes!("hdr_ps.cso"), None, Some(&mut pixel))?;
            d.CreateBuffer(&buffer, Some(&datos), Some(&mut parametros))?;
            Ok(Self {
                medida,
                salida,
                destino: destino.ok_or(E_FAIL)?,
                vertices: vertices.ok_or(E_FAIL)?,
                pixel: pixel.ok_or(E_FAIL)?,
                parametros: parametros.ok_or(E_FAIL)?,
            })
        }
    }

    pub fn convertir(
        &self,
        d: &ID3D11Device,
        c: &ID3D11DeviceContext,
        origen: &ID3D11Texture2D,
    ) -> Result<ID3D11Texture2D> {
        let mut vista = None;
        let area = D3D11_VIEWPORT {
            Width: self.medida.0 as f32,
            Height: self.medida.1 as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        unsafe {
            d.CreateShaderResourceView(origen, None, Some(&mut vista))?;
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.RSSetViewports(Some(&[area]));
            c.VSSetShader(&self.vertices, None);
            c.PSSetShader(&self.pixel, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.parametros.clone())]));
            c.PSSetShaderResources(0, Some(&[vista]));
            c.OMSetRenderTargets(Some(&[Some(self.destino.clone())]), None);
            c.Draw(3, 0);
            // Soltar el fotograma de Windows antes de devolverlo a la piscina.
            c.PSSetShaderResources(0, Some(&[None]));
            c.OMSetRenderTargets(None, None);
            c.PSSetConstantBuffers(0, Some(&[None]));
            c.VSSetShader(None, None);
            c.PSSetShader(None, None);
        }
        Ok(self.salida.clone())
    }
}

#[test]
fn solo_hdr_pide_coma_flotante() {
    assert!(matches!(formato(None), ColorFormat::Bgra8));
    assert!(matches!(formato(Some(1.0)), ColorFormat::Rgba16F));
    assert!(matches!(formato(Some(4.5)), ColorFormat::Rgba16F));
}

#[test]
#[ignore = "necesita D3D11"]
fn el_recorte_scrgb_sale_en_bgra_con_el_blanco_de_la_pantalla() {
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R16G16B16A16_FLOAT;
    use windows_capture::d3d11::{create_d3d_device, StagingTexture};
    let (d, c) = create_d3d_device().unwrap();
    // Dos pixeles de 16 bits flotantes por canal. El segundo es RGB(64,128,192)
    // con blanco SDR a 360 nits. En BGRA8 directo el azul se pierde.
    let datos = [0u16, 0, 0, 0, 0x3361, 0x3bc5, 0x40be, 0x3c00];
    let inicial = D3D11_SUBRESOURCE_DATA {
        pSysMem: datos.as_ptr().cast(),
        SysMemPitch: 16,
        ..Default::default()
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 2,
        Height: 1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let mut t = None;
    unsafe {
        d.CreateTexture2D(&desc, Some(&inicial), Some(&mut t))
            .unwrap()
    };
    let conversor = Conversor::nuevo(&d, (1, 1), (1, 0), 4.5).unwrap();
    let salida = conversor.convertir(&d, &c, &t.unwrap()).unwrap();
    let lectura = StagingTexture::new(&d, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM).unwrap();
    unsafe { c.CopyResource(lectura.texture(), &salida) };
    let mut mapa = D3D11_MAPPED_SUBRESOURCE::default();
    let pixel = unsafe {
        c.Map(lectura.texture(), 0, D3D11_MAP_READ, 0, Some(&mut mapa))
            .unwrap();
        let pixel = *mapa.pData.cast::<[u8; 4]>();
        c.Unmap(lectura.texture(), 0);
        pixel
    };
    assert_eq!(pixel, [192, 128, 64, 255]);
}

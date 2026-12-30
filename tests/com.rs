use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*, Threading::*},
        UI::Shell::{PropertiesSystem::*, *},
    },
};
#[test]
fn stream_bitmap() {
    unsafe {
        let dir = std::env::current_exe().unwrap();
        let dir = dir
            .ancestors()
            .find(|d| d.ends_with("debug") || d.ends_with("release"))
            .unwrap();
        let dll = std::env::var_os("PEEK_COM_DLL")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| dir.join("peek_thumb.dll"));
        let lib = LoadLibraryW(&HSTRING::from(dll.as_os_str())).unwrap();
        let get: unsafe extern "system" fn(
            *const GUID,
            *const GUID,
            *mut *mut std::ffi::c_void,
        ) -> HRESULT = std::mem::transmute(GetProcAddress(lib, s!("DllGetClassObject")).unwrap());
        let mut p = std::ptr::null_mut();
        get(
            &GUID::from_u128(0x38e60f995ab9445483fc1f19ebd25814),
            &IClassFactory::IID,
            &mut p,
        )
        .ok()
        .unwrap();
        let fac = IClassFactory::from_raw(p);
        let gdi = || GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS);
        let before = gdi();
        for name in ["rgb.psd", "light.exr", "sky.hdr", "sample.blend"] {
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../sandbox/oss-tests/fixtures")
                .join(name);
            let bytes = std::fs::read(file).unwrap();
            for _ in 0..100 {
                let stream = SHCreateMemStream(Some(&bytes)).unwrap();
                let init: IInitializeWithStream = fac.CreateInstance(None).unwrap();
                init.Initialize(&stream, 0).unwrap();
                let prov: IThumbnailProvider = init.cast().unwrap();
                let mut bmp = HBITMAP::default();
                let mut alpha = WTSAT_UNKNOWN;
                prov.GetThumbnail(128, &mut bmp, &mut alpha).unwrap();
                let mut obj = BITMAP::default();
                assert!(
                    GetObjectW(
                        bmp.into(),
                        std::mem::size_of::<BITMAP>() as _,
                        Some((&mut obj as *mut BITMAP).cast())
                    ) > 0
                );
                assert!(obj.bmWidth > 0 && obj.bmHeight > 0 && !obj.bmBits.is_null());
                assert!(std::slice::from_raw_parts(
                    obj.bmBits as *const u8,
                    (obj.bmWidth * obj.bmHeight * 4) as usize
                )
                .chunks_exact(4)
                .any(|c| c[3] > 0 && c[..3] != [0, 0, 0]));
                assert!(DeleteObject(bmp.into()).as_bool());
            }
            println!("{name} 100 GDI {before} -> {}", gdi());
            assert_eq!(gdi(), before);
        }
        drop(fac);
        FreeLibrary(lib).unwrap()
    }
}

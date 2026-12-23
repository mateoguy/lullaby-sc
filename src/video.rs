//! Видео для фона через Media Foundation: раскодирует и уменьшает видеокарта, поэтому процессор почти свободен.
use crate::stage::Film;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::path::Path;
use windows::{Win32::{Foundation::HMODULE, Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*}, Media::MediaFoundation::*, System::Com::*}, core::{GUID, HSTRING, Interface, Result}};

const FIRST_VIDEO: u32 = 0xFFFF_FFFC;
const ALL: u32 = 0xFFFF_FFFE;

pub struct Video { reader: IMFSourceReader, w: u32, h: u32, own: (u32, u32), /// Четверти оборота по часовой стрелке и ширина точки: телефон снимает боком, а старые камеры сплющивают.
    turn: u8, wide: f32, native: IMFMediaType, /// Просили ли кадры для видеокарты и такие ли они сейчас.
    fast: bool, pub planar: bool, full: bool, old: bool }

impl Video {
    /// `room`: сколько точек занимает окно. Больше раскодировать незачем, меньше было бы мыльно. `planar`: кадры для видеокарты (NV12), иначе обычные BGRX.
    pub fn open(path: &Path, room: (u32, u32), planar: bool) -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            // Без видеокарты тоже сработает, просто дороже.
            Self::with(path, room, planar, gpu().ok()).or_else(|_| Self::with(path, room, planar, None))
        }
    }

    unsafe fn with(path: &Path, room: (u32, u32), planar: bool, gpu: Option<IMFDXGIDeviceManager>) -> Result<Self> { unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 3)?;
        let attrs = attrs.unwrap();
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        if let Some(g) = &gpu {
            attrs.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, g)?;
            attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        }
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs)?;
        reader.SetStreamSelection(ALL, false)?;
        reader.SetStreamSelection(FIRST_VIDEO, true)?;
        let native = reader.GetNativeMediaType(FIRST_VIDEO, 0)?;
        let own = pair(native.GetUINT64(&MF_MT_FRAME_SIZE)?);
        let turn = (native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) / 90 % 4) as u8;
        let wide = native.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).map(pair).ok().filter(|p| p.0 > 0 && p.1 > 0).map_or(1.0, |p| (p.0 as f32 / p.1 as f32).clamp(0.25, 4.0));
        let mut v = Self { reader, w: 0, h: 0, own, turn, wide, native, fast: planar, planar, full: false, old: false };
        v.fit(room)?;
        // Ошибка раскодирования видна только на первом кадре.
        v.next(Some(&mut |_| {}))?;
        Ok(v)
    } }

    /// Размер, каким видео должно выглядеть на экране.
    pub fn size(&self) -> (f32, f32) { let (w, h) = (self.own.0.max(2) as f32 * self.wide, self.own.1.max(2) as f32); if self.turn % 2 == 1 { (h, w) } else { (w, h) } }

    /// Подгоняет размер кадра под окно. Ничего не делает, если он уже подходит.
    pub fn fit(&mut self, room: (u32, u32)) -> Result<()> {
        let (sw, sh) = (self.own.0.max(2), self.own.1.max(2));
        let room = if self.turn % 2 == 1 { (room.1, room.0) } else { room };
        let k = (room.0 as f64 / sw as f64).max(room.1 as f64 / sh as f64).min(1.0);
        let (w, h) = (((sw as f64 * k).ceil() as u32 + 1 & !1).min(sw & !1).max(2), ((sh as f64 * k).ceil() as u32 + 1 & !1).min(sh & !1).max(2));
        // Телефоны часто пишут полный диапазон яркости. Уменьшая такой кадр для видеокарты, Windows сжимает его второй раз, и цвета блёкнут.
        // С обычными точками ошибки нет, поэтому просим их, а без уменьшения всё верно и так.
        let bright = unsafe { self.native.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE) } == Ok(MFNominalRange_0_255.0 as u32);
        let planar = self.fast && !(bright && (w, h) != (sw & !1, sh & !1));
        if self.w > 0 && planar == self.planar && w.abs_diff(self.w) * 10 < self.w { return Ok(()) }
        self.planar = planar;
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, if self.planar { &MFVideoFormat_NV12 } else { &MFVideoFormat_RGB32 })?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
            // Поворот и форму точки оставляем как в файле: поворачиваем сами, иначе раскодировщик вписал бы снимок в чёрные поля.
            for g in [&MF_MT_PIXEL_ASPECT_RATIO] { if let Ok(v) = self.native.GetUINT64(g) { t.SetUINT64(g, v)?; } }
            if self.turn > 0 { t.SetUINT32(&MF_MT_VIDEO_ROTATION, self.turn as u32 * 90)?; }
            self.reader.SetCurrentMediaType(FIRST_VIDEO, None, &t)?;
            self.straight()?;
        }
        self.learn(w, h);
        Ok(())
    }

    /// Повёрнутое видео раскодировщик вписывает в чёрные поля. Просим не трогать: поворачиваем сами.
    unsafe fn straight(&self) -> Result<()> { unsafe {
        if self.turn == 0 { return Ok(()) }
        let all = self.reader.cast::<IMFSourceReaderEx>()?;
        for i in 0..8 {
            let mut one = None;
            if all.GetTransformForStream(FIRST_VIDEO, i, None, &mut one).is_err() { break }
            if let Some(p) = one.and_then(|t| t.cast::<IMFVideoProcessorControl>().ok()) { p.SetRotation(ROTATION_NONE)?; }
        }
        Ok(())
    } }

    /// Что на самом деле отдаёт раскодировщик: размер, диапазон яркости и таблица цветов.
    fn learn(&mut self, w: u32, h: u32) {
        let t = unsafe { self.reader.GetCurrentMediaType(FIRST_VIDEO) }.ok();
        let num = |g: &GUID| t.as_ref().and_then(|t| unsafe { t.GetUINT32(g) }.ok());
        (self.w, self.h) = t.as_ref().and_then(|t| unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE) }.ok()).map_or((w, h), pair);
        self.full = num(&MF_MT_VIDEO_NOMINAL_RANGE) == Some(MFNominalRange_0_255.0 as u32);
        self.old = match num(&MF_MT_YUV_MATRIX) { Some(m) if m == MFVideoTransferMatrix_BT601.0 as u32 => true, Some(m) if m != 0 => false, _ => self.own.1 <= 576 };
    }

    /// Следующий кадр: время в секундах и признак того, что видео началось заново. Точки получает `take`, если они нужны.
    pub fn next(&mut self, mut take: Option<&mut dyn FnMut(&Film)>) -> Result<(f64, bool)> {
        let mut looped = false;
        for _ in 0..200 {
            unsafe {
                let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
                self.reader.ReadSample(FIRST_VIDEO, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))?;
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 { self.learn(self.w, self.h); }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    if looped { break }
                    looped = true;
                    self.reader.SetCurrentPosition(&GUID::zeroed(), &0i64.into())?;
                    continue;
                }
                let Some(sample) = sample else { continue };
                if let Some(take) = &mut take { self.pixels(&sample, take)?; }
                return Ok((time as f64 / 1e7, looped));
            }
        }
        Err(windows::core::Error::from_hresult(MF_E_END_OF_STREAM))
    }

    unsafe fn pixels(&self, sample: &IMFSample, take: &mut dyn FnMut(&Film)) -> Result<()> { unsafe {
        let buf = sample.ConvertToContiguousBuffer()?;
        let film = |data, pitch: u32, rows| Film { data, pitch, rows, w: self.w, h: self.h, full: self.full, old: self.old, turn: self.turn, wide: self.wide };
        // Память раскодировщика читаем напрямую: у него свой шаг строк и бывают лишние строки снизу.
        if let Ok(b) = buf.cast::<IMF2DBuffer2>() {
            let (mut p, mut pitch, mut start, mut len) = (std::ptr::null_mut(), 0i32, std::ptr::null_mut(), 0u32);
            if b.Lock2DSize(MF2DBuffer_LockFlags_Read, &mut p, &mut pitch, &mut start, &mut len).is_ok() {
                let good = pitch > 0 && p == start;
                if good {
                    let rows = len / pitch as u32;
                    take(&film(std::slice::from_raw_parts(p, len as usize), pitch as u32, if self.planar { rows * 2 / 3 } else { rows }));
                }
                b.Unlock2D()?;
                if good { return Ok(()) }
            }
        }
        let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
        buf.Lock(&mut p, None, Some(&mut len))?;
        take(&film(std::slice::from_raw_parts(p, len as usize), if self.planar { self.w } else { self.w * 4 }, self.h));
        buf.Unlock()
    } }
}

fn pair(v: u64) -> (u32, u32) { ((v >> 32) as u32, v as u32) }

/// Обычная картинка из кадра BGRX.
pub fn rgb(f: &Film) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let (w, h, pitch) = (f.w as usize, f.h as usize, f.pitch as usize);
    if pitch < w * 4 || f.data.len() < pitch * (h - 1) + w * 4 { return None }
    let (tw, th) = if f.turn % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(tw as u32, th as u32);
    for (y, line) in out.make_mut_slice().chunks_exact_mut(tw).enumerate() {
        for (x, d) in line.iter_mut().enumerate() {
            let (sx, sy) = match f.turn { 1 => (y, h - 1 - x), 2 => (w - 1 - x, h - 1 - y), 3 => (w - 1 - y, x), _ => (x, y) };
            let s = &f.data[sy * pitch + sx * 4..][..3];
            *d = Rgba8Pixel { r: s[2], g: s[1], b: s[0], a: 255 };
        }
    }
    Some(out)
}

/// Один кадр для плитки. Заодно честная проверка, что файл вообще открывается.
pub fn still(path: &Path, w: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let mut out = None;
    Video::open(path, (w, 1), false).ok()?.next(Some(&mut |f| out = rgb(f))).ok()?;
    out
}

/// Несколько мелких кадров из разных мест видео: по ним видно поля и главное.
pub fn samples(path: &Path, w: u32) -> Vec<SharedPixelBuffer<Rgba8Pixel>> {
    let Ok(mut v) = Video::open(path, (w, 1), false) else { return vec![] };
    // Поток с номером 0xFFFFFFFF это сам файл: у него и спрашиваем длину.
    let long = unsafe { v.reader.GetPresentationAttribute(u32::MAX, &MF_PD_DURATION) }.ok().and_then(|p| u64::try_from(&p).ok()).unwrap_or(0);
    let mut out = vec![];
    for part in [0.08, 0.3, 0.55, 0.8] {
        if long > 0 && unsafe { v.reader.SetCurrentPosition(&GUID::zeroed(), &((long as f64 * part) as i64).into()) }.is_err() { break }
        let mut one = None;
        if v.next(Some(&mut |f| one = rgb(f))).is_err() { break }
        out.extend(one);
        if long == 0 { break }
    }
    out
}

unsafe fn gpu() -> Result<IMFDXGIDeviceManager> { unsafe {
    let mut device = None;
    D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
    let device = device.unwrap();
    let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
    let (mut token, mut mgr) = (0u32, None);
    MFCreateDXGIDeviceManager(&mut token, &mut mgr)?;
    let mgr = mgr.unwrap();
    mgr.ResetDevice(&device, token)?;
    Ok(mgr)
} }

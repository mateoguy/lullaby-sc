//! Холст фона: сцены, видео и картинки рисует видеокарта сразу в разрешении окна. Кадр остаётся в её памяти, Slint показывает его без копирования.
use crate::{backdrop::Kind, formula::Formula, frame::View, log};
use slint::wgpu_30::wgpu::*;
use std::{collections::HashMap, sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};

/// Ничего: окно ещё не готово. Some(None): видеокарты нет, фон рисуем по-простому.
static GPU: Mutex<Option<Option<(Device, Queue)>>> = Mutex::new(None);
static READY: Condvar = Condvar::new();

pub fn offer(g: Option<(Device, Queue)>) { *GPU.lock().unwrap() = Some(g); READY.notify_all(); }

/// Подключает холст к той же видеокарте, на которой рисует интерфейс.
pub fn hook(w: &slint::Window) {
    let off = cfg!(feature = "lab") && std::env::var_os("SC_NO_GPU").is_some();
    let r = w.set_rendering_notifier(move |state, api| if let slint::RenderingState::RenderingSetup = state {
        offer(match api { slint::GraphicsAPI::WGPU30 { device, queue, .. } if !off => {
            // Ошибка видеокарты не повод закрывать плеер посреди песни.
            device.on_uncaptured_error(Arc::new(|e| log(format!("видеокарта: {e}"))));
            Some((device.clone(), queue.clone()))
        } _ => { log("фон без видеокарты"); None } });
    });
    if r.is_err() { offer(None); }
}

pub fn gpu() -> Option<(Device, Queue)> {
    let g = GPU.lock().unwrap();
    READY.wait_timeout_while(g, Duration::from_secs(20), |g| g.is_none()).unwrap().0.clone().flatten()
}

/// Каким идёт снег: сколько снежинок и насколько они плотные.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fall { pub much: f32, pub thick: f32 }
impl Default for Fall { fn default() -> Self { Self { much: 0.5, thick: 0.5 } } }

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Paint { pub time: f32, pub beat: f32, pub tint: [f32; 3], pub accent: [f32; 3], pub other: [f32; 3], pub snow: f32, pub fall: Fall, pub drift: f32, pub light: bool, pub view: View }

/// Кадр видео в памяти. NV12 хранит яркость и цвет отдельно, так вдвое меньше копировать.
pub struct Film<'a> { pub data: &'a [u8], pub pitch: u32, pub rows: u32, pub w: u32, pub h: u32, pub full: bool, pub old: bool, /// Четверти оборота по часовой стрелке и ширина точки.
    pub turn: u8, pub wide: f32 }

struct Source { a: Texture, b: Texture, bind: BindGroup, bare: BindGroup, info: [f32; 4], turn: f32 }

pub struct Stage {
    /// Команды видеокарте отправляет только поток окна. Иначе они могут попасть на миг, когда у окна меняется размер, а wgpu этого не прощает.
    direct: bool,
    dev: Device, q: Queue, uni: Buffer, smp: Sampler, slots: BindGroupLayout, layout: PipelineLayout, pipes: HashMap<String, Option<RenderPipeline>>,
    ring: Vec<Texture>, at: usize, blank: Texture, /// Крошечная копия картинки: из неё получаются мягкие края.
    soft: Texture, source: Source, shrink: Option<RenderPipeline>,
    /// Доля разрешения окна: слабая видеокарта сама спускается ниже.
    pub scale: f32, pub cost: f32, calm: u32,
}

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const SOFT: &str = "мягкие края";

fn source_of(kind: &Kind, mine: Option<&(Formula, Option<Formula>)>) -> (String, String) {
    let body = match kind {
        Kind::Glow => include_str!("scenes/glow.wgsl"), Kind::Haze => include_str!("scenes/haze.wgsl"), Kind::Silk => include_str!("scenes/silk.wgsl"), Kind::Ink => include_str!("scenes/ink.wgsl"),
        Kind::Waves => include_str!("scenes/waves.wgsl"), Kind::Deep => include_str!("scenes/deep.wgsl"), Kind::Embers => include_str!("scenes/embers.wgsl"), Kind::Stars => include_str!("scenes/stars.wgsl"),
        Kind::Rain => include_str!("scenes/rain.wgsl"), Kind::Snow => include_str!("scenes/snow.wgsl"), Kind::Dusk => include_str!("scenes/dusk.wgsl"), Kind::City => include_str!("scenes/city.wgsl"), Kind::Vinyl => include_str!("scenes/vinyl.wgsl"),
        Kind::Picture(_) | Kind::Video(_) => include_str!("scenes/film.wgsl"),
        Kind::Off => include_str!("scenes/plain.wgsl"),
        Kind::Mine => {
            let (l, h) = mine.map_or(("0.0".into(), "0.0".into()), |(l, h)| (l.shader(), h.as_ref().map_or("0.0".into(), |h| h.shader())));
            let body = include_str!("scenes/mine.wgsl").replace("LIGHT", &l).replace("HUE", &h);
            return (format!("mine {l} {h}"), body)
        }
    };
    let key = match kind { Kind::Picture(_) | Kind::Video(_) => "film".into(), k => format!("{k:?}") };
    (key, body.into())
}

impl Stage {
    pub fn new(dev: Device, q: Queue) -> Self {
        let tex = |i| BindGroupLayoutEntry { binding: i, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None };
        let slots = dev.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &[
            BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::FRAGMENT, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            tex(1), tex(2), BindGroupLayoutEntry { binding: 3, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None }, tex(4) ] });
        let layout = dev.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&slots)], immediate_size: 0 });
        let uni = dev.create_buffer(&BufferDescriptor { label: None, size: 144, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let smp = dev.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, ..Default::default() });
        let blank = texture(&dev, 1, 1, 1, FORMAT);
        let soft = texture(&dev, 48, 27, 1, FORMAT);
        let bind = |soft| bind(&dev, &slots, &uni, [&blank, &blank, soft], &smp);
        let source = Source { a: blank.clone(), b: blank.clone(), bind: bind(&soft), bare: bind(&blank), info: [1.0, 1.0, 0.0, 0.0], turn: 0.0 };
        Self { direct: false, dev, q, uni, smp, slots, layout, pipes: HashMap::new(), ring: vec![], at: 0, blank, soft, source, shrink: None, scale: 1.0, cost: 0.0, calm: 0 }
    }

    /// Отправляет команды. Ответ: идут ли они уже и сколько микросекунд заняли, ноль значит «ещё в работе».
    fn send(&self, c: CommandBuffer) -> Arc<(AtomicBool, AtomicU64)> {
        let mark = Arc::new((AtomicBool::new(false), AtomicU64::new(0)));
        let (q, m) = (self.q.clone(), mark.clone());
        let go = move || {
            let sent = Instant::now();
            q.submit([c]);
            m.0.store(true, Relaxed);
            q.on_submitted_work_done(move || m.1.store(sent.elapsed().as_micros() as u64 + 1, Relaxed));
        };
        if self.direct { go() } else { let _ = slint::invoke_from_event_loop(go); }
        mark
    }

    fn pipe(&mut self, code: &str, format: TextureFormat) -> Option<RenderPipeline> {
        let scope = self.dev.push_error_scope(ErrorFilter::Validation);
        let module = self.dev.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(code.into()) });
        let p = self.dev.create_render_pipeline(&RenderPipelineDescriptor {
            label: None, layout: Some(&self.layout), primitive: PrimitiveState::default(), depth_stencil: None, multisample: MultisampleState::default(), multiview_mask: None, cache: None,
            vertex: VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(format.into())] }),
        });
        match now(scope.pop()) { Some(Some(e)) => { #[cfg(test)] println!("вместо шейдера: {e}"); log(format!("шейдер: {e}")); None } _ => Some(p) }
    }

    /// Готовит сцену. Ложь: видеокарта её не приняла.
    pub fn load(&mut self, kind: &Kind, mine: Option<&(Formula, Option<Formula>)>) -> bool {
        let (key, body) = source_of(kind, mine);
        if !self.pipes.contains_key(&key) {
            self.pipes.retain(|k, _| !k.starts_with("mine"));
            let t = Instant::now();
            let p = self.pipe(&format!("{}\n{body}", include_str!("scenes/common.wgsl")), FORMAT);
            log(format!("сцена {} готова за {} мс", key.chars().take(20).collect::<String>(), t.elapsed().as_millis()));
            self.pipes.insert(key.clone(), p);
        }
        self.pipes[&key].is_some()
    }

    /// Картинка целиком, вместе с уменьшенными копиями: тогда большие фото не рябят.
    pub fn picture(&mut self, w: u32, h: u32, rgba: &[u8], deep: bool) {
        let levels = if deep { 32 - w.max(h).leading_zeros() } else { 1 };
        if (self.source.a.width(), self.source.a.height(), self.source.a.mip_level_count()) != (w, h, levels) || self.source.info[2] != 0.0 {
            let a = texture(&self.dev, w, h, levels, FORMAT);
            self.plug(a, self.blank.clone(), [w as f32, h as f32, 0.0, 0.0]);
        }
        write(&self.q, &self.source.a, rgba, w * 4, w, h);
        if levels > 1 { self.mips(); }
    }

    pub fn film(&mut self, f: &Film) -> bool {
        let luma = f.pitch as usize * f.rows as usize;
        if f.data.len() < luma + f.pitch as usize * (f.h as usize / 2) || f.pitch < f.w { return false }
        if (self.source.a.width(), self.source.a.height()) != (f.w, f.h) || self.source.info[2] < 0.5 {
            let (a, b) = (texture(&self.dev, f.w, f.h, 1, TextureFormat::R8Unorm), texture(&self.dev, f.w / 2, f.h / 2, 1, TextureFormat::Rg8Unorm));
            let (w, h) = (f.w as f32 * f.wide, f.h as f32);
            let (w, h) = if f.turn % 2 == 1 { (h, w) } else { (w, h) };
            self.plug(a, b, [w, h, if f.full { 2.0 } else { 1.0 }, f.old as u8 as f32]);
            self.source.turn = f.turn as f32;
        }
        write(&self.q, &self.source.a, f.data, f.pitch, f.w, f.h);
        write(&self.q, &self.source.b, &f.data[luma..], f.pitch, f.w / 2, f.h / 2);
        true
    }

    /// Прежнее видео больше не нужно: освобождаем память видеокарты.
    pub fn unplug(&mut self) { self.plug(self.blank.clone(), self.blank.clone(), [1.0, 1.0, 0.0, 0.0]); }

    fn plug(&mut self, a: Texture, b: Texture, info: [f32; 4]) { let bind = |soft| bind(&self.dev, &self.slots, &self.uni, [&a, &b, soft], &self.smp); self.source = Source { bind: bind(&self.soft), bare: bind(&self.blank), a, b, info, turn: 0.0 }; }

    fn mips(&mut self) {
        if self.shrink.is_none() {
            let code = bare(&format!("{}\nfn scene(uv: vec2f) -> vec3f {{ return vec3f(0.0); }}", include_str!("scenes/common.wgsl")), "textureSampleLevel(tex, smp, at.xy * 2.0 / vec2f(max(textureDimensions(tex), vec2u(2u))), 0.0)");
            self.shrink = self.pipe(&code, FORMAT);
        }
        let Some(p) = &self.shrink else { return };
        let mut e = self.dev.create_command_encoder(&Default::default());
        for l in 1..self.source.a.mip_level_count() {
            let view = |l| self.source.a.create_view(&TextureViewDescriptor { base_mip_level: l, mip_level_count: Some(1), ..Default::default() });
            let b = bind_views(&self.dev, &self.slots, &self.uni, [&view(l - 1), &view(l - 1), &self.blank.create_view(&Default::default())], &self.smp);
            pass(&mut e, &view(l), p, &b);
        }
        self.send(e.finish());
    }

    /// Рисует кадр и ждёт, пока видеокарта освободится: очередь из кадров задержала бы сам интерфейс.
    pub fn draw(&mut self, kind: &Kind, mine: Option<&(Formula, Option<Formula>)>, size: (u32, u32), p: &Paint) -> Option<Texture> {
        if !self.load(kind, mine) { return None }
        // Картинки и видео всегда в полном разрешении: они дешёвые.
        let k = if matches!(kind, Kind::Picture(_) | Kind::Video(_) | Kind::Off) { 1.0 } else { self.scale };
        let (w, h) = (((size.0 as f32 * k) as u32).clamp(16, 7680), ((size.1 as f32 * k) as u32).clamp(16, 7680));
        if self.ring.first().is_none_or(|t| (t.width(), t.height()) != (w, h)) { self.ring = (0..3).map(|_| texture(&self.dev, w, h, 1, FORMAT)).collect(); }
        self.at = (self.at + 1) % 3;
        let to = self.ring[self.at].clone();
        self.render(kind, mine, &to, p);
        Some(to)
    }

    pub fn render(&mut self, kind: &Kind, mine: Option<&(Formula, Option<Formula>)>, to: &Texture, p: &Paint) {
        let (w, h) = (to.width() as f32, to.height() as f32);
        let c = |v: [f32; 3]| [v[0] / 255.0, v[1] / 255.0, v[2] / 255.0, 1.0];
        let all: Vec<u8> = [[w, h, p.time, p.beat], c(p.tint), c(p.accent), c(p.other), self.source.info, [p.snow, p.drift, p.light as u8 as f32, 0.0], [p.fall.much, p.fall.thick, self.source.turn, 0.0], p.view.at, p.view.edge].iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        self.q.write_buffer(&self.uni, 0, &all);
        let film = matches!(kind, Kind::Picture(_) | Kind::Video(_));
        if film && p.view.open() && !self.pipes.contains_key(SOFT) {
            let code = bare(&format!("{}\n{}", include_str!("scenes/common.wgsl"), include_str!("scenes/film.wgsl")), "vec4f(clamp(tiny(at.xy), vec3f(0.0), vec3f(1.0)), 1.0)");
            let made = self.pipe(&code, FORMAT);
            self.pipes.insert(SOFT.into(), made);
        }
        let Some(Some(pipe)) = self.pipes.get(&source_of(kind, mine).0) else { return };
        let mut e = self.dev.create_command_encoder(&Default::default());
        if let (true, Some(Some(small))) = (film && p.view.open(), self.pipes.get(SOFT)) { pass(&mut e, &self.soft.create_view(&Default::default()), small, &self.source.bare); }
        pass(&mut e, &to.create_view(&Default::default()), pipe, &self.source.bind);
        let (mark, asked) = (self.send(e.finish()), Instant::now());
        let took = || mark.1.load(Relaxed);
        while took() == 0 && asked.elapsed().as_millis() < 120 { let _ = self.dev.poll(PollType::Poll); if took() == 0 { std::thread::sleep(Duration::from_micros(600)); } }
        // Окно было занято своим делом: видеокарта тут ни при чём.
        if !mark.0.load(Relaxed) { return }
        let ms = if took() == 0 { 120.0 } else { took() as f32 / 1000.0 };
        self.cost += (ms - self.cost) * 0.12;
        self.calm += 1;
        // Подбираем разрешение не чаще раза в секунду, чтобы оно не прыгало.
        if self.calm > 45 {
            let next = if self.cost > 13.0 { (self.scale * 0.72).max(0.34) } else if self.cost < 3.5 && self.scale < 1.0 { (self.scale * 1.25).min(1.0) } else { self.scale };
            if next != self.scale { log(format!("фон: {:.1} мс, доля {:.2} -> {next:.2}", self.cost, self.scale)); self.scale = next; self.cost = 7.0; }
            self.calm = 0;
        }
    }

    /// Небольшая неподвижная картинка сцены для плитки.
    pub fn tile(&mut self, kind: &Kind, mine: Option<&(Formula, Option<Formula>)>, w: u32, h: u32, p: &Paint) -> Option<Texture> {
        if !self.load(kind, mine) { return None }
        let (cost, calm) = (self.cost, self.calm);
        let to = texture(&self.dev, w, h, 1, FORMAT);
        self.render(kind, mine, &to, p);
        (self.cost, self.calm) = (cost, calm);
        Some(to)
    }

    /// Точки кадра обратно в память: нужно проверкам.
    #[cfg(test)]
    pub fn read(&self, t: &Texture) -> Vec<u8> {
        let (w, h) = (t.width(), t.height());
        let row = (w * 4).next_multiple_of(256);
        let buf = self.dev.create_buffer(&BufferDescriptor { label: None, size: (row * h) as u64, usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut e = self.dev.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(t.as_image_copy(), TexelCopyBufferInfo { buffer: &buf, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, t.size());
        self.q.submit([e.finish()]);
        buf.map_async(MapMode::Read, .., |_| {});
        let _ = self.dev.poll(PollType::wait_indefinitely());
        let data = buf.get_mapped_range(..).unwrap();
        (0..h as usize).flat_map(|y| data[y * row as usize..][..w as usize * 4].to_vec()).collect()
    }
}

fn texture(dev: &Device, w: u32, h: u32, levels: u32, format: TextureFormat) -> Texture {
    let mut usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    if format == FORMAT { usage |= TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC; }
    dev.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 }, mip_level_count: levels, sample_count: 1, dimension: TextureDimension::D2, format, usage, view_formats: &[] })
}

fn write(q: &Queue, t: &Texture, data: &[u8], pitch: u32, w: u32, h: u32) {
    q.write_texture(t.as_image_copy(), data, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
}

fn bind(dev: &Device, l: &BindGroupLayout, uni: &Buffer, t: [&Texture; 3], s: &Sampler) -> BindGroup { let [a, b, c] = t.map(|t| t.create_view(&Default::default())); bind_views(dev, l, uni, [&a, &b, &c], s) }

/// Общие заготовки шейдеров, но со своим последним шагом: без снега и шума.
fn bare(code: &str, out: &str) -> String {
    code.replace("@fragment fn fs", "fn unused").replace("@builtin(position) at: vec4f) -> @location(0) vec4f", "at: vec4f) -> vec4f") + &format!("\n@fragment fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {{ return {out}; }}")
}

fn bind_views(dev: &Device, layout: &BindGroupLayout, uni: &Buffer, [a, b, c]: [&TextureView; 3], s: &Sampler) -> BindGroup {
    dev.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &[
        BindGroupEntry { binding: 0, resource: uni.as_entire_binding() }, BindGroupEntry { binding: 1, resource: BindingResource::TextureView(a) },
        BindGroupEntry { binding: 2, resource: BindingResource::TextureView(b) }, BindGroupEntry { binding: 3, resource: BindingResource::Sampler(s) }, BindGroupEntry { binding: 4, resource: BindingResource::TextureView(c) } ] })
}

fn pass(e: &mut CommandEncoder, to: &TextureView, pipe: &RenderPipeline, bind: &BindGroup) {
    let mut p = e.begin_render_pass(&RenderPassDescriptor { label: None, color_attachments: &[Some(RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
    p.set_pipeline(pipe);
    p.set_bind_group(0, bind, &[]);
    p.draw(0..3, 0..1);
}

/// В обычных программах ответы wgpu готовы сразу, поэтому отдельный исполнитель не нужен.
fn now<T>(f: impl Future<Output = T>) -> Option<T> {
    match std::pin::pin!(f).poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) { std::task::Poll::Ready(v) => Some(v), _ => None }
}

/// Своя видеокарта без окна: для проверок.
#[cfg(test)]
pub fn alone() -> Option<Stage> {
    let i = slint::wgpu_30::wgpu::Instance::new(InstanceDescriptor { backends: Backends::DX12, flags: Default::default(), memory_budget_thresholds: Default::default(), backend_options: Default::default(), display: None });
    let a = now(i.request_adapter(&RequestAdapterOptions::default()))?.ok()?;
    let (d, q) = now(a.request_device(&DeviceDescriptor { required_limits: a.limits(), ..Default::default() }))?.ok()?;
    Some(Stage { direct: true, ..Stage::new(d, q) })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Все сцены на одном листе: файл scenes.png во временной папке из SC_SHEET.
    #[test]
    fn every_scene_draws() {
        let Some(mut s) = alone() else { return println!("нет видеокарты") };
        let mine = (Formula::parse("smooth(0.2,0.9,noise(x*5+t*0.2,y*4)*0.7+0.5*sin(a*3+r*9-t))+beat*0.2").unwrap(), Some(Formula::parse("x*0.3+t*0.02").unwrap()));
        let moods = [([43.0, 38.0, 60.0], [216.0, 190.0, 248.0]), ([24.0, 48.0, 52.0], [150.0, 226.0, 214.0]), ([60.0, 36.0, 30.0], [255.0, 190.0, 150.0])];
        let (w, h) = (960u32, 540u32);
        let mut kinds = Kind::scenes().to_vec();
        kinds.push(Kind::Mine);
        let mut broken = vec![];
        for (n, k) in kinds.iter().enumerate() {
            let t0 = Instant::now();
            if !s.load(k, Some(&mine)) { broken.push(k); continue }
            let made = t0.elapsed().as_millis();
            let m = moods[n % 3];
            let p = Paint { time: 31.0, beat: 0.3, tint: m.0, accent: crate::media::vivid(m.1, 1.7), other: crate::media::turn(crate::media::vivid(m.1, 1.7), 0.13), ..Default::default() };
            let big = texture(&s.dev, 2560, 1440, 1, FORMAT);
            let t1 = Instant::now();
            for i in 0..20 { s.render(k, Some(&mine), &big, &Paint { time: i as f32, ..p }); }
            let ms = t1.elapsed().as_secs_f32() * 50.0;
            let t = s.tile(k, Some(&mine), w, h, &p).unwrap();
            let px = s.read(&t);
            let bright = px.chunks(4).map(|c| c[1] as u64).sum::<u64>() / (w * h) as u64;
            println!("{k:?}: собралась {made} мс, кадр 2560x1440 {ms:.1} мс, яркость {bright}");
            assert!((8..150).contains(&bright), "{k:?}: средняя яркость {bright}");
            if let Some(d) = std::env::var_os("SC_SHEET") { image::RgbaImage::from_raw(w, h, px).unwrap().save(std::path::Path::new(&d).join(format!("scene-{k:?}.png"))).unwrap(); }
        }
        assert!(broken.is_empty(), "не собрались: {broken:?}");
        // Снег поверх пустого фона и мелкая картинка, растянутая на весь экран.
        let p = Paint { time: 40.0, tint: [43.0, 42.0, 51.0], accent: [216.0, 212.0, 232.0], other: [200.0, 220.0, 250.0], snow: 1.0, drift: 1.0, ..Default::default() };
        let t = s.tile(&Kind::Off, None, w, h, &p).unwrap();
        let snow = s.read(&t);
        assert!(snow.chunks(4).filter(|c| c[0] > 150).count() > 5000, "снега не видно");
        // Ползунки: больше количество, больше белого; выше плотность, ярче снег; на нуле снега нет.
        let mut white = |much: f32, thick: f32| { let t = s.tile(&Kind::Off, None, w, h, &Paint { drift: 0.0, fall: Fall { much, thick }, ..p }).unwrap(); s.read(&t).chunks(4).map(|c| c[0] as u64).sum::<u64>() as f32 / (w * h) as f32 };
        let row = [white(0.0, 0.5), white(0.1, 0.5), white(0.3, 0.5), white(0.5, 0.5), white(0.51, 0.5), white(0.75, 0.5), white(1.0, 0.5)];
        println!("количество снега: {row:?}");
        assert!((row[0] - 43.0).abs() < 1.0, "на нуле идёт снег: {row:?}");
        assert!(row.windows(2).all(|r| r[1] > r[0]) && row[6] - row[0] > 2.0 * (row[3] - row[0]), "ползунок количества: {row:?}");
        assert!(row[4] - row[3] < 1.0, "на середине скачок: {row:?}");
        let col = [white(0.5, 0.0), white(0.5, 0.25), white(0.5, 0.5), white(0.5, 1.0)];
        println!("плотность снега: {col:?}");
        let storm = { let t1 = Instant::now(); for _ in 0..20 { s.draw(&Kind::Off, None, (2560, 1440), &Paint { fall: Fall { much: 1.0, thick: 1.0 }, ..p }); } t1.elapsed().as_secs_f32() * 50.0 };
        println!("метель, кадр 2560x1440 {storm:.1} мс");
        assert!(col[0] > row[0] && col.windows(2).all(|r| r[1] > r[0] + 0.3) && col[3] - row[0] > 2.0 * (col[2] - row[0]), "ползунок плотности: {col:?}");
        let small: Vec<u8> = (0..64 * 36u32).flat_map(|i| { let on = ((i % 64) / 8 + i / 64 / 6) % 2 == 0; if on { [220, 120, 60, 255] } else { [20, 40, 90, 255] } }).collect();
        s.picture(64, 36, &small, true);
        let film = Kind::Picture(Default::default());
        let pic = { let t = s.tile(&film, None, w, h, &Paint::default()).unwrap(); s.read(&t) };
        let at = |x: usize, y: usize| pic[(y * w as usize + x) * 4] as i32;
        assert!((at(60, 45) - 220).abs() < 8 && (at(180, 45) - 20).abs() < 8, "цвета картинки уехали: {} {}", at(60, 45), at(180, 45));
        // Вертикальный снимок в широком окне: середина его, а по бокам мягкое продолжение, не чёрное и без резкого края.
        let tall: Vec<u8> = (0..90 * 160u32).flat_map(|i| if i / 90 < 80 { [200, 60, 40, 255] } else { [40, 80, 200, 255] }).collect();
        s.picture(90, 160, &tall, true);
        let view = crate::frame::target((w as f32, h as f32), (90.0, 160.0), &Default::default());
        assert!(view.open());
        let px = { let t = s.tile(&film, None, w, h, &Paint { view, ..Default::default() }).unwrap(); s.read(&t) };
        let at = |x: usize, y: usize| { let c = &px[(y * w as usize + x) * 4..][..3]; [c[0] as i32, c[1] as i32, c[2] as i32] };
        assert!((at(480, 60)[0] - 200).abs() < 8 && (at(480, 480)[2] - 200).abs() < 8, "середина: {:?} {:?}", at(480, 60), at(480, 480));
        assert!(at(4, 60)[0] > 90 && at(955, 500)[2] > 90, "бока: {:?} {:?}", at(4, 60), at(955, 500));
        assert!((1..960).all(|x| (at(x, 60)[0] - at(x - 1, 60)[0]).abs() < 12), "резкий край");
        // Кадр вырезан ровно оттуда, откуда просили: левая верхняя четверть.
        let quarter = crate::frame::View { at: [0.0, 0.0, 0.5, 0.25], edge: [0.0, 0.0, 1.0, 1.0] };
        let px = { let t = s.tile(&film, None, w, h, &Paint { view: quarter, ..Default::default() }).unwrap(); s.read(&t) };
        assert!(px.chunks(4).all(|c| (c[0] as i32 - 200).abs() < 8), "в кадр попало лишнее");
        if let Some(d) = std::env::var_os("SC_SHEET") { for (n, px) in [("scene-SnowOver.png", snow), ("scene-Small.png", pic)] { image::RgbaImage::from_raw(w, h, px).unwrap().save(std::path::Path::new(&d).join(n)).unwrap(); } }
    }
    /// То же, что посчитал процессор, должно получиться и у видеокарты.
    #[test]
    fn formulas_agree_with_the_gpu() {
        let Some(mut s) = alone() else { return };
        let p = Paint { time: 2.0, beat: 1.0, tint: [0.0; 3], accent: [255.0; 3], other: [255.0; 3], ..Default::default() };
        for f in ["x", "y*0.5", "0.5+0.5*sin(x*6)", "(1+2*3-4)/6", "2^3^2/1024", "7%4/6", "min(3,2)/4+max(0,0.25)", "clamp(9,0,1)*0.3", "mix(0,1,0.3)", "t*beat/4", "sqrt(-1)+0.2", "1/0+0.4", "-2^2/-8", "step(0.5,x)", "smooth(0.2,0.8,x)", "sign(x-0.5)*0.3+0.4", "abs(x-0.5)", "exp(-x)", "fract(x*3)", "r", "a/7+0.5"] {
            let want = Formula::parse(f).unwrap();
            let mine = (want.clone(), None);
            let t = s.tile(&Kind::Mine, Some(&mine), 64, 40, &p).unwrap_or_else(|| panic!("{f}: видеокарта не приняла"));
            let (px, mut row) = (s.read(&t), vec![0.0; 64]);
            for y in [3usize, 20, 36] {
                want.row((y as f32 + 0.5) / 40.0, 2.0, 1.0, 1.6, &mut row, &mut vec![]);
                for x in [5usize, 21, 47, 60] { let (got, v) = (px[(y * 64 + x) * 4] as f32 / 255.0, row[x].clamp(0.0, 1.0) * 0.62); assert!((got - v).abs() < 0.012, "{f} в ({x},{y}): {got} вместо {v}"); }
            }
        }
    }
}

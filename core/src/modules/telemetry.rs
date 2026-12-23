//! Mesures système et images par seconde. Une valeur que le matériel n'expose pas reste `None` : rien n'est inventé.
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use windows::core::PCWSTR;
use windows::Win32::System::Performance::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Gpu {
    pub name: String,
    pub driver: String,
    /// D'où viennent les valeurs.
    pub source: String,
    pub usage: Option<f32>,
    pub mem_usage: Option<f32>,
    pub temp: Option<f32>,
    pub power: Option<f32>,
    pub clock: Option<f32>,
    pub mem_clock: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub shared_used: Option<u64>,
    pub fan: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub pid: u32,
    pub cpu: Option<f32>,
    pub ram: Option<u64>,
    pub gpu: Option<f32>,
    pub vram: Option<u64>,
    pub shared: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Frames {
    pub fps: f32,
    pub frametime: f32,
    pub avg: f32,
    pub low1: Option<f32>,
    pub low01: Option<f32>,
    pub latency: Option<f32>,
    pub stutters: u32,
    pub count: u64,
    /// Temps d'image récents (ms), pour le graphique.
    pub graph: Vec<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sample {
    pub t: i64,
    pub cpu: Option<f32>,
    pub cores: Vec<f32>,
    pub cpu_mhz: Option<f32>,
    pub ram_total: u64,
    pub ram_used: u64,
    pub committed: Option<u64>,
    pub disk_read: Option<f64>,
    pub disk_write: Option<f64>,
    pub disk_busy: Option<f32>,
    pub gpu: Option<Gpu>,
    pub game: Option<Game>,
    pub frames: Option<Frames>,
}

pub fn os_version() -> Option<String> {
    System::long_os_version()
}

// ───────────── Compteurs de performance Windows (PDH) ─────────────

struct Pdh {
    query: PDH_HQUERY,
    counters: Vec<Option<PDH_HCOUNTER>>,
}

// L'identifiant de requête n'est utilisé que par le fil qui possède le collecteur.
unsafe impl Send for Pdh {}

const PATHS: [&str; 9] = [
    r"\Processor Information(_Total)\Processor Frequency",
    r"\Processor Information(_Total)\% Processor Performance",
    r"\Memory\Committed Bytes",
    r"\PhysicalDisk(_Total)\Disk Read Bytes/sec",
    r"\PhysicalDisk(_Total)\Disk Write Bytes/sec",
    r"\PhysicalDisk(_Total)\% Idle Time",
    r"\GPU Engine(*)\Utilization Percentage",
    r"\GPU Process Memory(*)\Dedicated Usage",
    r"\GPU Process Memory(*)\Shared Usage",
];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

impl Pdh {
    fn new() -> Option<Self> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            // Noms anglais : ils fonctionnent quelle que soit la langue de Windows.
            let counters = PATHS
                .iter()
                .map(|p| {
                    let mut c = PDH_HCOUNTER::default();
                    (PdhAddEnglishCounterW(query, PCWSTR(wide(p).as_ptr()), 0, &mut c) == 0).then_some(c)
                })
                .collect();
            PdhCollectQueryData(query);
            Some(Pdh { query, counters })
        }
    }

    fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }

    fn value(&self, i: usize) -> Option<f64> {
        unsafe {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            let ok = PdhGetFormattedCounterValue(self.counters[i]?, PDH_FMT_DOUBLE, None, &mut v) == 0 && v.CStatus == 0;
            ok.then(|| v.Anonymous.doubleValue)
        }
    }

    fn array(&self, i: usize) -> Vec<(String, f64)> {
        unsafe {
            let Some(c) = self.counters[i] else { return vec![] };
            let (mut size, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return vec![];
            }
            // Tampon aligné sur 8 octets : il contient des structures puis leurs noms.
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return vec![];
            }
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .filter(|x| x.FmtValue.CStatus <= 1)
                .filter_map(|x| Some((x.szName.to_string().ok()?, x.FmtValue.Anonymous.doubleValue)))
                .collect()
        }
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Comme le Gestionnaire des tâches : on additionne par moteur, puis on retient le plus chargé.
pub fn gpu_engine_usage(instances: &[(String, f64)], pid: Option<u32>) -> Option<f32> {
    let prefix = pid.map(|p| format!("pid_{p}_"));
    let mut engines: BTreeMap<&str, f64> = BTreeMap::new();
    for (name, v) in instances {
        if prefix.as_ref().is_some_and(|p| !name.starts_with(p)) {
            continue;
        }
        // Le moteur physique est identifié par tout ce qui suit « luid_ ».
        let key = name.find("luid_").map_or(name.as_str(), |i| &name[i..]);
        *engines.entry(key).or_default() += v;
    }
    engines.values().copied().reduce(f64::max).map(|v| v.min(100.0) as f32)
}

fn sum_pid(instances: &[(String, f64)], pid: u32) -> Option<u64> {
    let prefix = format!("pid_{pid}_");
    let found: Vec<f64> = instances.iter().filter(|(n, _)| n.starts_with(&prefix)).map(|(_, v)| *v).collect();
    (!found.is_empty()).then(|| found.iter().sum::<f64>() as u64)
}

pub struct Collector {
    sys: System,
    pdh: Option<Pdh>,
    nvml: Option<Nvml>,
}

impl Collector {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        Collector { sys, pdh: Pdh::new(), nvml: Nvml::init().ok() }
    }

    pub fn cpu_name(&self) -> String {
        self.sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default()
    }

    fn nvidia(&self) -> Option<Gpu> {
        let nvml = self.nvml.as_ref()?;
        let d = nvml.device_by_index(0).ok()?;
        let util = d.utilization_rates().ok();
        let mem = d.memory_info().ok();
        Some(Gpu {
            name: d.name().unwrap_or_default(),
            driver: nvml.sys_driver_version().unwrap_or_default(),
            source: "NVIDIA NVML".into(),
            usage: util.as_ref().map(|u| u.gpu as f32),
            mem_usage: util.as_ref().map(|u| u.memory as f32),
            temp: d.temperature(TemperatureSensor::Gpu).ok().map(|v| v as f32),
            power: d.power_usage().ok().map(|mw| mw as f32 / 1000.0),
            clock: d.clock_info(Clock::Graphics).ok().map(|v| v as f32),
            mem_clock: d.clock_info(Clock::Memory).ok().map(|v| v as f32),
            vram_used: mem.as_ref().map(|m| m.used),
            vram_total: mem.as_ref().map(|m| m.total),
            shared_used: None,
            fan: d.fan_speed(0).ok().map(|v| v as f32),
        })
    }

    /// Une mesure. `pid` désigne le processus du jeu s'il tourne.
    pub fn sample(&mut self, pid: Option<u32>) -> Sample {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let cores: Vec<f32> = self.sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        let mut s = Sample {
            t: chrono::Utc::now().timestamp_millis(),
            cpu: Some(self.sys.global_cpu_usage()),
            ram_total: self.sys.total_memory(),
            ram_used: self.sys.used_memory(),
            gpu: self.nvidia(),
            ..Default::default()
        };
        let mut game = pid.map(|pid| {
            let p = Pid::from_u32(pid);
            self.sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[p]), true, ProcessRefreshKind::nothing().with_cpu().with_memory());
            let found = self.sys.process(p);
            Game { pid, cpu: found.map(|x| x.cpu_usage() / cores.len().max(1) as f32), ram: found.map(|x| x.memory()), ..Default::default() }
        });
        if let Some(pdh) = &self.pdh {
            pdh.collect();
            s.cpu_mhz = pdh.value(0).zip(pdh.value(1)).map(|(base, perf)| (base * perf / 100.0) as f32);
            s.committed = pdh.value(2).map(|v| v as u64);
            s.disk_read = pdh.value(3);
            s.disk_write = pdh.value(4);
            s.disk_busy = pdh.value(5).map(|idle| (100.0 - idle).clamp(0.0, 100.0) as f32);
            let engines = pdh.array(6);
            if s.gpu.is_none() {
                if let Some(usage) = gpu_engine_usage(&engines, None) {
                    s.gpu = Some(Gpu { source: "Compteurs Windows".into(), usage: Some(usage), ..Default::default() });
                }
            }
            if let Some(g) = game.as_mut() {
                g.gpu = gpu_engine_usage(&engines, Some(g.pid));
                g.vram = sum_pid(&pdh.array(7), g.pid);
                g.shared = sum_pid(&pdh.array(8), g.pid);
                if let Some(gpu) = s.gpu.as_mut() {
                    gpu.shared_used = g.shared;
                }
            }
        }
        s.cores = cores;
        s.game = game;
        s
    }
}

impl Default for Collector {
    fn default() -> Self {
        Self::new()
    }
}

// ───────────── Images par seconde (PresentMon) ─────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub ms: f32,
    pub latency: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct Columns {
    ms: usize,
    latency: Option<usize>,
}

/// Repère les colonnes par leur nom : PresentMon 1.x et 2.x n'emploient pas la même casse.
pub fn parse_header(line: &str) -> Option<Columns> {
    let cols: Vec<String> = line.trim().trim_start_matches('\u{feff}').split(',').map(|c| c.trim().to_lowercase()).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| cols.iter().position(|c| c == n));
    Some(Columns { ms: find(&["msbetweenpresents", "frametime"])?, latency: find(&["msuntildisplayed", "displaylatency"]) })
}

pub fn parse_line(c: &Columns, line: &str) -> Option<Frame> {
    let v: Vec<&str> = line.trim().split(',').collect();
    let number = |i: usize| v.get(i).and_then(|x| x.trim().parse::<f32>().ok()).filter(|x| x.is_finite());
    let ms = number(c.ms).filter(|x| *x > 0.0 && *x < 60_000.0)?;
    Some(Frame { ms, latency: c.latency.and_then(number).filter(|x| *x > 0.0) })
}

/// FPS moyen des `share` images les plus lentes. `None` tant qu'il n'y en a pas assez.
fn low(sorted_desc: &[f32], share: f32, minimum: usize) -> Option<f32> {
    if sorted_desc.len() < minimum {
        return None;
    }
    let n = ((sorted_desc.len() as f32 * share).ceil() as usize).max(1);
    Some(1000.0 * n as f32 / sorted_desc[..n].iter().sum::<f32>())
}

/// Saccade : image au moins 2,5 fois plus longue que la médiane, et d'au moins 8 ms de plus.
pub fn stats(frames: &[f32]) -> Option<Frames> {
    if frames.is_empty() {
        return None;
    }
    let mut sorted = frames.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let median = sorted[sorted.len() / 2];
    let total: f64 = frames.iter().map(|x| *x as f64).sum();
    // FPS « actuel » : les images de la dernière seconde.
    let (mut recent, mut n) = (0.0f32, 0usize);
    for ms in frames.iter().rev() {
        recent += ms;
        n += 1;
        if recent >= 1000.0 {
            break;
        }
    }
    Some(Frames {
        fps: 1000.0 * n as f32 / recent,
        frametime: recent / n as f32,
        avg: (1000.0 * frames.len() as f64 / total) as f32,
        low1: low(&sorted, 0.01, 100),
        low01: low(&sorted, 0.001, 1000),
        latency: None,
        stutters: sorted.iter().take_while(|x| **x > median * 2.5 && **x > median + 8.0).count() as u32,
        count: frames.len() as u64,
        graph: frames[frames.len().saturating_sub(120)..].to_vec(),
    })
}

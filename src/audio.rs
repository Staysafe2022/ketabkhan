
use std::path::Path;

/// A header may promise more sound than the file holds, even hours of it: a recording cut short, or one saved while it was being
/// made. It then says what is there.
fn mend_length(raw: &mut [u8]) {
    let number = |b: &[u8]| b.iter().rev().fold(0usize, |n, &x| n << 8 | x as usize);
    let (mut at, mut frame) = (12, 1);
    while at + 8 <= raw.len() {
        let (size, there) = (number(&raw[at + 4..at + 8]), raw.len() - at - 8);
        if &raw[at..at + 4] == b"fmt " && there >= 14 {
            frame = number(&raw[at + 20..at + 22]).max(1);
        }
        if &raw[at..at + 4] == b"data" {
            if size > there {
                raw[at + 4..at + 8].copy_from_slice(&((there - there % frame) as u32).to_le_bytes());
            }
            return;
        }
        let Some(next) = size.checked_add(size % 2).and_then(|s| s.checked_add(8)).and_then(|s| at.checked_add(s)) else {
            return;
        };
        if next <= at {
            return;
        }
        at = next;
    }
}

/// Cap decoded WAV frames (~2 hours at 24 kHz) to prevent OOM from crafted audio headers.
const MAX_WAV_FRAMES: usize = 24_000 * 7200;

pub fn read_wav(path: &Path) -> Result<(Vec<f32>, u32), String> {
    let mut raw = crate::vault::read_bytes(path).map_err(|e| e.to_string())?;
    let parsed = (|| -> Result<(Vec<f32>, u32), String> {
        mend_length(&mut raw);
        let mut r = hound::WavReader::new(std::io::Cursor::new(&raw)).map_err(|e| e.to_string())?;
        let spec = r.spec();
        if spec.sample_rate == 0 || !(1..=32).contains(&spec.bits_per_sample) || spec.channels == 0 || spec.channels > 8 {
            return Err("این فایل صوتی خراب است.".into());
        }
        let ch = spec.channels as usize;
        let max_samples = MAX_WAV_FRAMES.saturating_mul(ch);
        let data: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => r.samples::<f32>().take(max_samples).map_while(Result::ok).collect(),
            hound::SampleFormat::Int => {
                let scale = (1u64 << (spec.bits_per_sample - 1)) as f64;
                r.samples::<i32>().take(max_samples).map_while(Result::ok).map(|s| (s as f64 / scale) as f32).collect()
            }
        };
        let mono = if ch == 1 {
            data
        } else {
            data.chunks(ch).map(|c| (c.iter().map(|x| *x as f64).sum::<f64>() / ch as f64) as f32).collect()
        };
        Ok((mono, spec.sample_rate))
    })();
    crate::ffi::wipe::bytes(&mut raw);
    parsed
}

pub fn to_pcm16(audio: &[f32]) -> Vec<i16> {
    audio.iter().map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16).collect()
}

pub fn wav_bytes(audio: &[f32], rate: u32) -> Vec<u8> {
    let pcm = to_pcm16(audio);
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
    let data_len = u32::try_from(pcm.len().saturating_mul(2)).unwrap_or(u32::MAX - 36);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(data_len.saturating_add(36)).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..200 {
        term *= q / (k as f64 * k as f64);
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    sum
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let y = std::f64::consts::PI * x;
        y.sin() / y
    }
}

fn firwin_kaiser(numtaps: usize, cutoff: f64, beta: f64) -> Vec<f64> {
    let alpha = 0.5 * (numtaps as f64 - 1.0);
    let mut h: Vec<f64> = (0..numtaps).map(|i| cutoff * sinc(cutoff * (i as f64 - alpha))).collect();
    let i0b = bessel_i0(beta);
    for (n, v) in h.iter_mut().enumerate() {
        let r = 2.0 * n as f64 / (numtaps as f64 - 1.0) - 1.0;
        *v *= bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0b;
    }
    let s: f64 = h.iter().sum();
    h.iter().map(|v| v / s).collect()
}

pub(crate) fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

pub fn resample_poly(x: &[f32], up: usize, down: usize) -> Vec<f32> {
    if x.is_empty() || up == 0 || down == 0 {
        return Vec::new();
    }
    let g = gcd(up, down);
    let (up, down) = (up / g, down / g);
    if up == 1 && down == 1 {
        return x.to_vec();
    }
    let n_in = x.len();
    let n_out = ((n_in as u128 * up as u128).div_ceil(down as u128)).min(MAX_WAV_FRAMES as u128) as usize;
    let max_rate = up.max(down);
    // Avoid multi-million-tap FIR DoS on unusual/prime sample rates (e.g. 191999 Hz -> 24000 Hz).
    if max_rate > 640 {
        let step = down as f64 / up as f64;
        let last = n_in - 1;
        return (0..n_out).map(|k| {
            let pos = k as f64 * step;
            let i = (pos as usize).min(last);
            let frac = (pos - i as f64) as f32;
            let j = (i + 1).min(last);
            x[i] + (x[j] - x[i]) * frac
        }).collect();
    }
    let half_len = 10 * max_rate;
    let mut h = firwin_kaiser(2 * half_len + 1, 1.0 / max_rate as f64, 5.0);
    for v in h.iter_mut() {
        *v *= up as f64;
    }
    let n_pre_pad = down - half_len % down;
    let n_pre_remove = (half_len + n_pre_pad) / down;
    let out_len = |len_h: usize| ((n_in.max(1) - 1) * up + len_h - 1) / down + 1;
    let mut n_post_pad = 0;
    while out_len(h.len() + n_pre_pad + n_post_pad) < n_out + n_pre_remove {
        n_post_pad += 1;
    }
    let mut hp = vec![0.0f64; n_pre_pad];
    hp.extend_from_slice(&h);
    hp.extend(std::iter::repeat_n(0.0, n_post_pad));
    let mut y = Vec::with_capacity(n_out);
    for k in n_pre_remove..n_pre_remove + n_out {
        let n = k * down;
        let mut acc = 0.0f64;
        let lo = if n + 1 > hp.len() { (n + 1 - hp.len()).div_ceil(up) } else { 0 };
        let hi = (n / up).min(n_in.saturating_sub(1));
        if n_in > 0 && lo <= hi {
            for i in lo..=hi {
                acc += x[i] as f64 * hp[n - i * up];
            }
        }
        y.push(acc as f32);
    }
    y
}

pub fn voice_pitch(x: &[f32], rate: usize) -> Option<f64> {
    voice_quality(x, rate).0
}

/// Returns `(median_pitch_hz, voiced_frame_fraction)` over active frames.
/// Real speech has clear harmonic periodicity (voiced_fraction >= 0.16); static/noise/hiss has near-zero.
pub fn voice_quality(x: &[f32], rate: usize) -> (Option<f64>, f64) {
    let (p, _, _, vf) = voice_quality_parts(x, rate);
    (p, vf)
}

/// Returns `(overall_pitch, first_half_pitch, tail_third_pitch, voiced_frame_fraction)`.
/// First/tail medians are computed in time order before sorting, catching mid-chunk voice/pitch switches.
pub fn voice_quality_parts(x: &[f32], rate: usize) -> (Option<f64>, Option<f64>, Option<f64>, f64) {
    let (overall, first, _mid, tail, vf) = voice_quality_thirds(x, rate);
    (overall, first, tail, vf)
}

/// Returns `(overall_pitch, first_third_pitch, mid_third_pitch, tail_third_pitch, voiced_frame_fraction)`.
/// Splitting into thirds catches both mid-sentence and tail speaker switches even on short (~0.5 s) chunks.
pub fn voice_quality_thirds(x: &[f32], rate: usize) -> (Option<f64>, Option<f64>, Option<f64>, Option<f64>, f64) {
    let n = (rate as f64 * 0.04) as usize;
    let hop = (rate as f64 * 0.01) as usize;
    let lo = rate / 400;
    let hi = rate / 55;
    if rate < 400 || x.len() < n * 3 || n == 0 || hop == 0 || lo == 0 || hi <= lo || hi > 2 * n {
        return (None, None, None, None, 0.0);
    }
    let mut planner = realfft::RealFftPlanner::<f64>::new();
    let fwd = planner.plan_fft_forward(2 * n);
    let inv = planner.plan_fft_inverse(2 * n);
    let mut pitches = Vec::new();
    let mut first = Vec::new();
    let mut mid = Vec::new();
    let mut tail = Vec::new();
    let mut frames = 0usize;
    let mut start = 0;
    let third1 = x.len() / 3;
    let third2 = (x.len() * 2) / 3;
    let mut buf = fwd.make_input_vec();
    let mut spec = fwd.make_output_vec();
    let mut ac = inv.make_output_vec();
    while start < x.len() - n {
        let frame_pos = start;
        let fr = &x[start..start + n];
        start += hop;
        let mean = fr.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
        let energy: f64 = fr.iter().map(|v| (*v as f64 - mean).powi(2)).sum();
        if energy <= 1e-4 {
            continue;
        }
        frames += 1;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = if i < n { fr[i] as f64 - mean } else { 0.0 };
        }
        if fwd.process(&mut buf, &mut spec).is_err() {
            return (None, None, None, None, 0.0);
        }
        for c in spec.iter_mut() {
            *c = realfft::num_complex::Complex::new(c.norm_sqr(), 0.0);
        }
        if inv.process(&mut spec, &mut ac).is_err() {
            return (None, None, None, None, 0.0);
        }
        let mut best = lo;
        for l in lo..hi {
            if ac[l] > ac[best] {
                best = l;
            }
        }
        // Prefer the earliest clear local peak within 85% of the global max to avoid octave-halving (f0/2).
        if ac[0] != 0.0 && ac[best] / ac[0] > 0.45 {
            let thresh = ac[best] * 0.85;
            let mut pick = best;
            for l in (lo + 1)..best.min(hi.saturating_sub(1)) {
                if ac[l] >= thresh && ac[l] >= ac[l - 1] && ac[l] >= ac[l + 1] {
                    pick = l;
                    break;
                }
            }
            let f0 = rate as f64 / pick as f64;
            pitches.push(f0);
            if frame_pos < third1 {
                first.push(f0);
            } else if frame_pos < third2 {
                mid.push(f0);
            } else {
                tail.push(f0);
            }
        }
    }
    let voiced_frac = if frames == 0 { 0.0 } else { pitches.len() as f64 / frames as f64 };
    if frames < 2 || pitches.len() < 2 {
        return (None, None, None, None, voiced_frac);
    }
    let (first_part, mid_part, tail_part) = if pitches.len() >= 12 {
        (
            (first.len() >= 2).then(|| median(&mut first)),
            (mid.len() >= 2).then(|| median(&mut mid)),
            (tail.len() >= 2).then(|| median(&mut tail)),
        )
    } else {
        (None, None, None)
    };
    (Some(median(&mut pitches)), first_part, mid_part, tail_part, voiced_frac)
}

/// Detects metallic digital buzzing, screeching, static, or codec rail-clipping in synthesized audio (<1 ms).
/// Clean Persian speech has moderate first-difference spectral slope, low ZCR, and near-zero hard clipping;
/// collapsed FlowLM/Mimi digital noise trips one or more of these physical bounds immediately.
// A short burst can be masked by a much longer clean phrase in the aggregate check.
/// Recognizes sustained, loud oscillation near the top of the spectrum.
pub(crate) fn has_digital_burst(x: &[f32], rate: usize) -> bool {
    let frame = (rate / 25).max(64);
    let mut consecutive = 0;
    for window in x.windows(frame).step_by(frame / 2) {
        let mut energy = 0.0;
        let mut difference = 0.0;
        let mut crossings = 0;
        let mut previous = window[0];
        for &sample in window {
            energy += sample * sample;
            difference += (sample - previous).powi(2);
            crossings += usize::from(sample.is_sign_negative() != previous.is_sign_negative());
            previous = sample;
        }
        let harsh = energy > frame as f32 * 0.06f32.powi(2)
            && difference > energy * 1.75f32.powi(2)
            && crossings as f32 > frame as f32 * 0.58;
        consecutive = if harsh { consecutive + 1 } else { 0 };
        if consecutive >= 3 {
            return true;
        }
    }
    false
}

pub fn is_digital_noise(x: &[f32], rate: usize) -> bool {
    if x.len() < (rate / 12).max(64) {
        return false;
    }
    let mut sum_sq = 0.0f64;
    let mut diff_sq = 0.0f64;
    let mut zc = 0usize;
    let mut clipped = 0usize;
    let mut active = 0usize;
    let mut prev = x[0];
    for &v in x {
        if !v.is_finite() || v.abs() > 3.5 {
            return true;
        }
        let vf = v as f64;
        sum_sq += vf * vf;
        let d = vf - prev as f64;
        diff_sq += d * d;
        if v.abs() >= 0.02 {
            active += 1;
            if v.abs() >= 0.96 {
                clipped += 1;
            }
            if (v >= 0.0) != (prev >= 0.0) {
                zc += 1;
            }
        }
        prev = v;
    }
    if active < (rate / 25).max(32) || sum_sq <= 1e-7 || sum_sq.is_nan() {
        return false;
    }
    let clip_frac = clipped as f64 / active as f64;
    if clip_frac > 0.03 {
        return true;
    }
    // First-difference RMS / signal RMS: clean speech ~0.15..0.90; harsh digital hash/screech >1.32
    let diff_ratio = (diff_sq / sum_sq).sqrt();
    if diff_ratio > 1.32 {
        return true;
    }
    // Active-sample zero-crossing rate: speech ~0.04..0.24; broadband noise/metallic buzz >0.38
    let zcr = zc as f64 / active as f64;
    zcr > 0.38
}

pub fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n == 0 {
        return f64::NAN;
    }
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub fn rms(x: &[f32]) -> f64 {
    if x.is_empty() {
        return f64::NAN;
    }
    (x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len() as f64).sqrt()
}

pub fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    (0..n).map(|i| (a as f64 + (b as f64 - a as f64) * i as f64 / (n - 1) as f64) as f32).collect()
}

pub fn fade_edges(mut audio: Vec<f32>, rate: usize, ms: usize) -> Vec<f32> {
    let n = (rate * ms / 1000).min(audio.len() / 2);
    if n > 1 {
        let ramp = linspace(0.0, 1.0, n);
        let len = audio.len();
        for i in 0..n {
            audio[i] *= ramp[i];
            audio[len - n + i] *= ramp[n - 1 - i];
        }
    }
    audio
}

/// Active-speech RMS loudness normalizer with smooth soft-knee peak limiting.
/// Ensures all built-in voice models and user recordings ("صدای من") play at the exact same
/// comfortable volume level without ever clipping transients.
pub fn normalize_loudness(mut audio: Vec<f32>, rate: usize, target_rms: f64) -> Vec<f32> {
    if audio.is_empty() || target_rms <= 0.0 || target_rms.is_nan() {
        return audio;
    }
    let frame = (rate / 50).max(1); // 20 ms analysis frames
    let mut energies: Vec<f64> = Vec::with_capacity(audio.len() / frame + 1);
    let mut max_e = 0.0f64;
    for chunk in audio.chunks(frame) {
        let e = rms(chunk);
        if e.is_finite() {
            if e > max_e {
                max_e = e;
            }
            energies.push(e);
        }
    }
    if max_e <= 1e-4 || max_e.is_nan() {
        return audio;
    }
    // Measure only active speech frames (ignoring silence/pauses between clauses)
    let floor = (0.15 * max_e).max(0.004);
    let (mut sum_sq, mut count) = (0.0f64, 0usize);
    for e in energies {
        if e >= floor {
            sum_sq += e * e;
            count += 1;
        }
    }
    let active_rms = if count > 0 { (sum_sq / count as f64).sqrt() } else { rms(&audio) };
    if !(active_rms.is_finite() && active_rms > 1e-5) {
        return audio;
    }
    let gain = (target_rms / active_rms).clamp(0.25, 4.5) as f32;
    let knee = 0.88f32;
    let head = 0.08f32;
    for x in audio.iter_mut() {
        let y = *x * gain;
        let ay = y.abs();
        *x = if ay <= knee {
            y
        } else {
            y.signum() * (knee + head * ((ay - knee) / head).tanh())
        };
    }
    audio
}



fn biquad(x: &mut [f32], b: [f64; 3], a: [f64; 3]) {
    let (b0, b1, b2, a1, a2) = (b[0] / a[0], b[1] / a[0], b[2] / a[0], a[1] / a[0], a[2] / a[0]);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for v in x.iter_mut() {
        let x0 = *v as f64;
        let y0 = b0 * x0 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x0;
        y2 = y1;
        y1 = y0;
        *v = y0 as f32;
    }
}

fn notch(x: &mut [f32], rate: usize, f: f64, q: f64) {
    let w = 2.0 * std::f64::consts::PI * f / rate as f64;
    let alpha = w.sin() / (2.0 * q);
    biquad(x, [1.0, -2.0 * w.cos(), 1.0], [1.0 + alpha, -2.0 * w.cos(), 1.0 - alpha]);
}

pub fn high_pass(x: &[f32], rate: usize, f: f64) -> Vec<f32> {
    let w = 2.0 * std::f64::consts::PI * f / rate as f64;
    let alpha = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
    let c = w.cos();
    let mut y = x.to_vec();
    biquad(&mut y, [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + alpha, -2.0 * c, 1.0 - alpha]);
    y
}

fn tone_power(x: &[f32], rate: usize, f: f64) -> f64 {
    let c = 2.0 * (2.0 * std::f64::consts::PI * f / rate as f64).cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for v in x {
        let s0 = *v as f64 + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    (s1 * s1 + s2 * s2 - c * s1 * s2).max(0.0)
}

pub fn mains_hum(x: &[f32], rate: usize) -> Option<f64> {
    if x.len() < rate {
        return None;
    }
    [50.0f64, 60.0].into_iter().find(|&f| {
        let around = (tone_power(x, rate, f - 8.0) + tone_power(x, rate, f + 8.0)) / 2.0;
        tone_power(x, rate, f) > 12.0 * around.max(1e-12) && tone_power(x, rate, f) > 1e-7 * x.len() as f64 * x.len() as f64
    })
}

pub fn dehum(x: Vec<f32>, rate: usize) -> Vec<f32> {
    let cut = voice_pitch(&x, rate).map(|p| (0.7 * p).clamp(50.0, 80.0)).unwrap_or(60.0);
    let hum = mains_hum(&x, rate);
    let mut x = high_pass(&high_pass(&x, rate, cut), rate, cut);
    if let Some(f) = hum {
        for k in 1..=3 {
            notch(&mut x, rate, f * k as f64, 16.0);
        }
    }
    x
}

pub fn settle_tail(mut a: Vec<f32>, rate: usize) -> Vec<f32> {
    let f = (rate / 100).max(1);
    if a.len() < 30 * f {
        return a;
    }
    let hp = high_pass(&a, rate, 150.0);
    let env: Vec<f64> = hp.chunks(f).map(rms).collect();
    let mut sorted = env.clone();
    sorted.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    let level = sorted[sorted.len() * 9 / 10];
    if level <= 1e-6 || level.is_nan() {
        return a;
    }
    let Some(last) = env.iter().rposition(|e| *e >= 0.008 * level) else { return a };
    let keep = ((last + 1) * f + rate * 23 / 100).min(a.len());
    if a.len() - keep < 4 * f {
        return a;
    }
    a.truncate(keep);
    let n = (8 * f).min(a.len());
    let start = a.len() - n;
    for i in 0..n {
        let g = 0.5 + 0.5 * (std::f64::consts::PI * i as f64 / n as f64).cos();
        a[start + i] *= g as f32;
    }
    a
}


#[cfg(test)]
mod tests {
    #[test]
    fn local_digital_burst_does_not_get_averaged_into_clean_speech() {
        let rate = 24_000;
        let mut audio: Vec<f32> = (0..rate * 3)
            .map(|i| 0.18 * (std::f32::consts::TAU * 190.0 * i as f32 / rate as f32).sin())
            .collect();
        assert!(!super::has_digital_burst(&audio, rate));
        for (i, sample) in audio[rate..rate + rate / 10].iter_mut().enumerate() {
            *sample = if i % 2 == 0 { 0.25 } else { -0.25 };
        }
        assert!(!super::is_digital_noise(&audio, rate));
        assert!(super::has_digital_burst(&audio, rate));
    }
}

/// Make the quiet gaps inside speech shorter (`factor` < 1) or longer (> 1). A gap is a run of at least 120 ms
/// that is far below the speech level; the start and the end of the sound are left alone, and a gap never gets
/// shorter than 60 ms, so words never run together. Used for the "reading rhythm" choice.
pub fn scale_pauses(a: Vec<f32>, rate: usize, factor: f64) -> Vec<f32> {
    if rate == 0 || !factor.is_finite() || factor <= 0.0 || (factor - 1.0).abs() < 0.02 || a.len() < rate {
        return a;
    }
    let frame = (rate / 100).max(1);
    let frames = a.len() / frame;
    if frames == 0 {
        return a;
    }
    let level: Vec<f32> = (0..frames).map(|i| rms(&a[i * frame..(i + 1) * frame]) as f32).collect();
    let mut sorted = level.clone();
    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let loud = sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)];
    if loud <= 1e-5 {
        return a;
    }
    let quiet: Vec<bool> = level.iter().map(|l| *l < loud * 0.05).collect();
    let min_run = 12;
    let floor = rate * 60 / 1000;
    let mut out: Vec<f32> = Vec::with_capacity(a.len());
    let mut at = 0usize; // first sample not yet copied
    let mut i = 0usize;
    while i < frames {
        if !quiet[i] {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < frames && quiet[j] {
            j += 1;
        }
        let edge = i == 0 || j == frames;
        if !edge && j - i >= min_run {
            let (s, e) = (i * frame, j * frame);
            let len = e - s;
            let want = ((len as f64 * factor) as usize).max(floor.min(len));
            out.extend_from_slice(&a[at..s]);
            let half = want / 2;
            if want <= len {
                out.extend_from_slice(&a[s..s + half]);
                out.extend_from_slice(&a[e - (want - half)..e]);
            } else {
                out.extend_from_slice(&a[s..s + len / 2]);
                out.extend(std::iter::repeat_n(0f32, want - len));
                out.extend_from_slice(&a[s + len / 2..e]);
            }
            at = e;
        }
        i = j;
    }
    out.extend_from_slice(&a[at..]);
    out
}

#[cfg(test)]
mod pause_tests {
    use super::scale_pauses;

    fn tone(n: usize) -> Vec<f32> {
        (0..n).map(|i| 0.3 * (i as f32 * 0.2).sin()).collect()
    }

    #[test]
    fn gaps_scale_and_speech_stays() {
        let rate = 16000;
        let mut a = vec![0f32; 4000]; // quiet start (kept)
        a.extend(tone(rate)); // 1 s speech
        a.extend(vec![0f32; rate / 2]); // 0.5 s gap
        a.extend(tone(rate)); // 1 s speech
        a.extend(vec![0f32; 4000]); // quiet end (kept)
        let n = a.len();
        let shorter = scale_pauses(a.clone(), rate, 0.5);
        assert_eq!(n - shorter.len(), rate / 4, "gap should lose a quarter second");
        let longer = scale_pauses(a.clone(), rate, 2.0);
        assert_eq!(longer.len() - n, rate / 2, "gap should gain half a second");
        assert_eq!(scale_pauses(a.clone(), rate, 1.0).len(), n);
        // never shorter than 60 ms
        let tiny = scale_pauses(a.clone(), rate, 0.01);
        assert_eq!(n - tiny.len(), rate / 2 - rate * 60 / 1000);
    }

    #[test]
    fn voice_quality_parts_detects_tail_pitch_drop() {
        let rate = 24000usize;
        let mut x = Vec::with_capacity(rate * 9 / 10);
        for i in 0..(rate * 9 / 10) {
            let t = i as f64 / rate as f64;
            let f0 = if t < 0.6 { 160.0 } else { 85.0 };
            let s = 0.3 * (2.0 * std::f64::consts::PI * f0 * t).sin()
                + 0.15 * (2.0 * std::f64::consts::PI * 2.0 * f0 * t).sin();
            x.push(s as f32);
        }
        let (overall, first, tail, vf) = super::voice_quality_parts(&x, rate);
        assert!(vf > 0.9, "vf={vf}");
        let overall = overall.expect("overall pitch");
        let first = first.expect("first-half pitch");
        let tail = tail.expect("tail pitch");
        assert!((145.0..=175.0).contains(&overall), "overall={overall}");
        assert!((145.0..=175.0).contains(&first), "first={first}");
        assert!((75.0..=95.0).contains(&tail), "tail={tail}");
    }

    #[test]
    fn voice_quality_thirds_detects_mid_sentence_speaker_switch() {
        let rate = 24000usize;
        let mut x = Vec::with_capacity(rate * 9 / 10);
        for i in 0..(rate * 9 / 10) {
            let t = i as f64 / rate as f64;
            let f0 = if (0.3..0.6).contains(&t) { 220.0 } else { 110.0 };
            let s = 0.3 * (2.0 * std::f64::consts::PI * f0 * t).sin()
                + 0.15 * (2.0 * std::f64::consts::PI * 2.0 * f0 * t).sin();
            x.push(s as f32);
        }
        let (_overall, first, mid, tail, _vf) = super::voice_quality_thirds(&x, rate);
        assert!((100.0..=120.0).contains(&first.unwrap()));
        assert!((205.0..=235.0).contains(&mid.unwrap()));
        assert!((100.0..=120.0).contains(&tail.unwrap()));
    }
}

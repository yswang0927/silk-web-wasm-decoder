use std::ffi::c_void;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
mod wasm_runtime {
    use std::alloc::{alloc, dealloc, Layout};
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static ALLOCS: RefCell<HashMap<usize, Layout>> = RefCell::new(HashMap::new());
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn silk_wasm_malloc(size: usize, align: usize) -> *mut u8 {
        let align = align.max(1).next_power_of_two();
        let layout = match Layout::from_size_align(size.max(1), align) {
            Ok(layout) => layout,
            Err(_) => return std::ptr::null_mut(),
        };

        let ptr = unsafe { alloc(layout) };
        if !ptr.is_null() {
            ALLOCS.with(|map| {
                map.borrow_mut().insert(ptr as usize, layout);
            });
        }
        ptr
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn silk_wasm_free(ptr: *mut u8) {
        if ptr.is_null() {
            return;
        }

        if let Some(layout) = ALLOCS.with(|map| map.borrow_mut().remove(&(ptr as usize))) {
            unsafe { dealloc(ptr, layout) };
        }
    }
}

/// 对应 SKP_Silk_SDK_API.h 中的 SKP_SILK_SDK_DecControlStruct
#[repr(C)]
struct DecControl {
    api_sample_rate: i32,
    frame_size: i32,
    frames_per_packet: i32,
    more_internal_decoder_frames: i32,
    in_band_fec_offset: i32,
}

extern "C" {
    fn SKP_Silk_SDK_Get_Decoder_Size(dec_size_bytes: *mut i32) -> i32;
    fn SKP_Silk_SDK_InitDecoder(dec_state: *mut c_void) -> i32;
    fn SKP_Silk_SDK_Decode(
        dec_state: *mut c_void,
        dec_control: *mut DecControl,
        lost_flag: i32,
        in_data: *const u8,
        n_bytes_in: i32,
        samples_out: *mut i16,
        n_samples_out: *mut i16,
    ) -> i32;

    fn lame_init() -> *mut c_void;
    fn lame_set_num_channels(gfp: *mut c_void, channels: i32) -> i32;
    fn lame_set_in_samplerate(gfp: *mut c_void, sample_rate: i32) -> i32;
    fn lame_set_brate(gfp: *mut c_void, bitrate: i32) -> i32;
    fn lame_set_mode(gfp: *mut c_void, mode: i32) -> i32;
    fn lame_set_quality(gfp: *mut c_void, quality: i32) -> i32;
    fn lame_init_params(gfp: *mut c_void) -> i32;
    fn lame_encode_buffer(
        gfp: *mut c_void,
        buffer_l: *const i16,
        buffer_r: *const i16,
        num_samples: i32,
        mp3_buf: *mut u8,
        mp3_buf_size: i32,
    ) -> i32;
    fn lame_encode_flush(gfp: *mut c_void, mp3_buf: *mut u8, mp3_buf_size: i32) -> i32;
    fn lame_close(gfp: *mut c_void) -> i32;
}

const MPEG_MODE_MONO: i32 = 3;
const SILK_MAX_FRAMES_PER_PACKET: usize = 5;
const SILK_SUPPORTED_RATES: [u32; 7] = [8000, 12000, 16000, 24000, 32000, 44100, 48000];
const MP3_SUPPORTED_RATES: [u32; 9] = [
    8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000,
];

struct DecodedPcm {
    samples: Vec<i16>,
    sample_rate: u32,
}

struct LameGuard(*mut c_void);

impl Drop for LameGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { lame_close(self.0) };
        }
    }
}

fn decode_silk_to_pcm(silk_bytes: &[u8], sample_rate: u32) -> Result<DecodedPcm, String> {
    let sr = if sample_rate == 0 { 24000 } else { sample_rate };
    if !SILK_SUPPORTED_RATES.contains(&sr) {
        return Err(format!("不支持的 SILK 输出采样率: {} Hz", sr));
    }

    let mut cursor = if silk_bytes.starts_with(&[0x02]) {
        &silk_bytes[1..]
    } else {
        silk_bytes
    };

    const SILK_HEADER: &[u8] = b"#!SILK_V3";
    if !cursor.starts_with(SILK_HEADER) {
        return Err("无效的 SILK v3 文件头（缺少 #!SILK_V3）".to_string());
    }
    cursor = &cursor[SILK_HEADER.len()..];

    let mut dec_size: i32 = 0;
    let ret = unsafe { SKP_Silk_SDK_Get_Decoder_Size(&mut dec_size) };
    if ret != 0 || dec_size <= 0 {
        return Err("获取 SILK 解码器状态大小失败".to_string());
    }

    // 使用 u64 切片保证 8 字节对齐，满足 C 结构体 SKP_Silk_decoder_state 的对齐要求
    let mut dec_state = vec![0u64; (dec_size as usize).div_ceil(std::mem::size_of::<u64>())];
    let ret = unsafe { SKP_Silk_SDK_InitDecoder(dec_state.as_mut_ptr() as *mut c_void) };
    if ret != 0 {
        return Err("初始化 SILK 解码器失败".to_string());
    }

    let mut dec_control = DecControl {
        api_sample_rate: sr as i32,
        frame_size: 0,
        frames_per_packet: 1,
        more_internal_decoder_frames: 0,
        in_band_fec_offset: 0,
    };

    let mut pcm_samples: Vec<i16> = Vec::with_capacity(sr as usize * 5);
    let mut frame_buf = [0i16; 2048];

    while cursor.len() >= 2 {
        let n_bytes = i16::from_le_bytes([cursor[0], cursor[1]]);
        cursor = &cursor[2..];

        if n_bytes < 0 {
            break;
        }
        let n_bytes_usize = n_bytes as usize;
        if n_bytes_usize > cursor.len() {
            break;
        }

        let packet = &cursor[..n_bytes_usize];
        cursor = &cursor[n_bytes_usize..];

        if n_bytes_usize == 0 {
            // 0 字节包表示丢包/DTX 静音帧，使用 lost_flag = 1 触发 PLC 补偿
            let frames_to_conceal = dec_control.frames_per_packet.clamp(1, SILK_MAX_FRAMES_PER_PACKET as i32);
            for _ in 0..frames_to_conceal {
                let mut n_samples_out: i16 = 0;
                let ret = unsafe {
                    SKP_Silk_SDK_Decode(
                        dec_state.as_mut_ptr() as *mut c_void,
                        &mut dec_control,
                        1,
                        std::ptr::null(),
                        0,
                        frame_buf.as_mut_ptr(),
                        &mut n_samples_out,
                    )
                };
                if ret != 0 {
                    return Err(format!("SILK 丢包补偿解码失败，错误码: {}", ret));
                }
                if n_samples_out > 0 {
                    pcm_samples.extend_from_slice(&frame_buf[..n_samples_out as usize]);
                }
            }
            continue;
        }

        let mut frames = 0usize;
        loop {
            frames += 1;
            if frames > SILK_MAX_FRAMES_PER_PACKET {
                return Err("SILK 数据包帧数异常，超出最大限制".to_string());
            }

            let mut n_samples_out: i16 = 0;
            let ret = unsafe {
                SKP_Silk_SDK_Decode(
                    dec_state.as_mut_ptr() as *mut c_void,
                    &mut dec_control,
                    0,
                    packet.as_ptr(),
                    n_bytes as i32,
                    frame_buf.as_mut_ptr(),
                    &mut n_samples_out,
                )
            };

            if ret != 0 {
                return Err(format!("SILK 帧解码失败，错误码: {}", ret));
            }

            if n_samples_out > 0 {
                pcm_samples.extend_from_slice(&frame_buf[..n_samples_out as usize]);
            }

            if dec_control.more_internal_decoder_frames == 0 {
                break;
            }
        }
    }

    if pcm_samples.is_empty() {
        return Err("未解码出有效音频数据".to_string());
    }

    Ok(DecodedPcm {
        samples: pcm_samples,
        sample_rate: sr,
    })
}

fn decode_silk_to_wav(silk_bytes: &[u8], sample_rate: u32) -> Result<Vec<u8>, String> {
    let pcm = decode_silk_to_pcm(silk_bytes, sample_rate)?;
    encode_wav(&pcm.samples, pcm.sample_rate)
}

fn decode_silk_to_mp3(
    silk_bytes: &[u8],
    sample_rate: u32,
    bitrate_kbps: u32,
) -> Result<Vec<u8>, String> {
    let pcm = decode_silk_to_pcm(silk_bytes, sample_rate)?;
    encode_mp3(&pcm.samples, pcm.sample_rate, bitrate_kbps)
}

fn encode_mp3(pcm: &[i16], sample_rate: u32, bitrate_kbps: u32) -> Result<Vec<u8>, String> {
    if !MP3_SUPPORTED_RATES.contains(&sample_rate) {
        return Err(format!("不支持的 MP3 采样率: {} Hz", sample_rate));
    }

    let bitrate = if bitrate_kbps == 0 { 64 } else { bitrate_kbps };
    if bitrate > 320 {
        return Err(format!("不支持的 MP3 码率: {} kbps", bitrate));
    }

    let gfp = LameGuard(unsafe { lame_init() });
    if gfp.0.is_null() {
        return Err("初始化 LAME 编码器失败".to_string());
    }

    macro_rules! lame_call {
        ($call:expr, $msg:literal) => {{
            let ret = unsafe { $call };
            if ret < 0 {
                return Err(format!("{}，错误码: {}", $msg, ret));
            }
        }};
    }

    lame_call!(lame_set_num_channels(gfp.0, 1), "设置 MP3 声道数失败");
    lame_call!(lame_set_in_samplerate(gfp.0, sample_rate as i32), "设置 MP3 采样率失败");
    lame_call!(lame_set_brate(gfp.0, bitrate as i32), "设置 MP3 码率失败");
    lame_call!(lame_set_mode(gfp.0, MPEG_MODE_MONO), "设置 MP3 模式失败");
    lame_call!(lame_set_quality(gfp.0, 2), "设置 MP3 质量失败");
    lame_call!(lame_init_params(gfp.0), "初始化 LAME 参数失败");

    let mut mp3 = Vec::with_capacity(pcm.len() / 4 + 8192);
    let mut mp3_buf = [0u8; 16384];
    const CHUNK: usize = 1152;

    for chunk in pcm.chunks(CHUNK) {
        let written = unsafe {
            lame_encode_buffer(
                gfp.0,
                chunk.as_ptr(),
                std::ptr::null(),
                chunk.len() as i32,
                mp3_buf.as_mut_ptr(),
                mp3_buf.len() as i32,
            )
        };
        if written < 0 {
            return Err(format!("MP3 编码失败，错误码: {}", written));
        }
        mp3.extend_from_slice(&mp3_buf[..written as usize]);
    }

    let flushed = unsafe { lame_encode_flush(gfp.0, mp3_buf.as_mut_ptr(), mp3_buf.len() as i32) };
    if flushed < 0 {
        return Err(format!("MP3 flush 失败，错误码: {}", flushed));
    }
    mp3.extend_from_slice(&mp3_buf[..flushed as usize]);

    if mp3.is_empty() {
        return Err("MP3 编码结果为空".to_string());
    }

    Ok(mp3)
}

/// 将 .silk 解码并封装为 .wav（浏览器 WASM 入口）
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn silk_to_wav(silk_bytes: &[u8], sample_rate: u32) -> Result<Vec<u8>, JsValue> {
    decode_silk_to_wav(silk_bytes, sample_rate).map_err(|e| JsValue::from_str(&e))
}

/// 将 .silk 解码并编码为 .mp3（浏览器 WASM 入口）
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn silk_to_mp3(
    silk_bytes: &[u8],
    sample_rate: u32,
    bitrate_kbps: u32,
) -> Result<Vec<u8>, JsValue> {
    decode_silk_to_mp3(silk_bytes, sample_rate, bitrate_kbps)
        .map_err(|e| JsValue::from_str(&e))
}

#[cfg(not(target_arch = "wasm32"))]
fn jni_convert<'caller, F>(
    mut env: jni::EnvUnowned<'caller>,
    input: jni::objects::JByteArray<'caller>,
    handler: F,
) -> jni::sys::jbyteArray
where
    F: FnOnce(&[u8]) -> Result<Vec<u8>, String>,
{
    use jni::objects::JByteArray;
    use jni::strings::JNIString;
    use jni::Outcome;

    let outcome = env
        .with_env(|env| -> jni::errors::Result<jni::sys::jbyteArray> {
            if input.is_null() {
                env.throw_new(
                    jni::jni_str!("java/lang/IllegalArgumentException"),
                    JNIString::from("input silkBytes 不能为 null"),
                )?;
                return Ok(std::ptr::null_mut());
            }

            let silk_bytes = env.convert_byte_array(input)?;
            match handler(&silk_bytes) {
                Ok(data) => {
                    let arr: JByteArray<'_> = env.byte_array_from_slice(&data)?;
                    Ok(arr.into_raw() as jni::sys::jbyteArray)
                }
                Err(msg) => {
                    let msg = JNIString::from(msg.as_str());
                    env.throw_new(jni::jni_str!("java/lang/IllegalArgumentException"), msg)?;
                    Ok(std::ptr::null_mut())
                }
            }
        })
        .into_outcome();

    match outcome {
        Outcome::Ok(ptr) => ptr,
        Outcome::Err(_) | Outcome::Panic(_) => std::ptr::null_mut(),
    }
}

/// JNI: org.silkdecoder.SilkDecoder.silkToWav(byte[], int)
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_silkdecoder_SilkDecoder_silkToWav<'caller>(
    env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    input: jni::objects::JByteArray<'caller>,
    sample_rate: jni::sys::jint,
) -> jni::sys::jbyteArray {
    jni_convert(env, input, |silk_bytes| {
        let sr = u32::try_from(sample_rate)
            .map_err(|_| format!("采样率不能为负数: {}", sample_rate))?;
        decode_silk_to_wav(silk_bytes, sr)
    })
}

/// JNI: org.silkdecoder.SilkDecoder.silkToMp3(byte[], int, int)
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_silkdecoder_SilkDecoder_silkToMp3<'caller>(
    env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    input: jni::objects::JByteArray<'caller>,
    sample_rate: jni::sys::jint,
    bitrate_kbps: jni::sys::jint,
) -> jni::sys::jbyteArray {
    jni_convert(env, input, |silk_bytes| {
        let sr = u32::try_from(sample_rate)
            .map_err(|_| format!("采样率不能为负数: {}", sample_rate))?;
        let br = u32::try_from(bitrate_kbps)
            .map_err(|_| format!("码率不能为负数: {}", bitrate_kbps))?;
        decode_silk_to_mp3(silk_bytes, sr, br)
    })
}

fn encode_wav(pcm: &[i16], sample_rate: u32) -> Result<Vec<u8>, String> {
    let byte_len = pcm
        .len()
        .checked_mul(2)
        .ok_or_else(|| "PCM 数据长度溢出".to_string())?;
    let data_size = u32::try_from(byte_len)
        .map_err(|_| "PCM 数据超过 WAV 4GB 上限".to_string())?;
    let riff_size = data_size
        .checked_add(36)
        .ok_or_else(|| "WAV 文件大小超过 4GB 上限".to_string())?;

    let mut wav = Vec::with_capacity(44 + byte_len);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());

    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());

    for &sample in pcm {
        wav.extend_from_slice(&sample.to_le_bytes());
    }

    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silk_to_wav_smoke() {
        for silk in [
            include_bytes!("../www/silks/test1.silk").as_slice(),
            include_bytes!("../www/silks/test2.silk").as_slice(),
            include_bytes!("../www/silks/test3.silk").as_slice(),
        ] {
            let wav = decode_silk_to_wav(silk, 24000).expect("decode wav failed");
            assert!(wav.starts_with(b"RIFF"));
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 24000);
            assert!(wav.len() > 44);
        }
    }

    #[test]
    fn silk_without_0x02_prefix() {
        let silk = include_bytes!("../www/silks/test1.silk");
        let without_prefix = if silk.starts_with(&[0x02]) {
            &silk[1..]
        } else {
            silk.as_slice()
        };
        let wav = decode_silk_to_wav(without_prefix, 0).expect("decode without 0x02 failed");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 24000);
    }

    #[test]
    fn silk_zero_length_plc_frame() {
        let silk = include_bytes!("../www/silks/test1.silk");
        // 在首个包之后插入一个 n_bytes == 0 的 DTX/丢包帧，确保不会报错
        let header_end = if silk.starts_with(&[0x02]) { 10 } else { 9 };
        let first_len = i16::from_le_bytes([silk[header_end], silk[header_end + 1]]) as usize;
        let split_at = header_end + 2 + first_len;

        let mut with_plc = Vec::with_capacity(silk.len() + 2);
        with_plc.extend_from_slice(&silk[..split_at]);
        with_plc.extend_from_slice(&0i16.to_le_bytes());
        with_plc.extend_from_slice(&silk[split_at..]);

        let wav = decode_silk_to_wav(&with_plc, 24000).expect("decode with PLC frame failed");
        assert!(wav.len() > 44);
    }

    #[test]
    fn silk_invalid_inputs() {
        assert!(decode_silk_to_wav(b"", 24000).is_err());
        assert!(decode_silk_to_wav(b"NOT_SILK", 24000).is_err());
        assert!(decode_silk_to_wav(b"#!SILK_V3", 24000).is_err());
        assert!(decode_silk_to_wav(include_bytes!("../www/silks/test1.silk"), 12345).is_err());
    }

    #[test]
    fn silk_to_mp3_smoke() {
        let silk = include_bytes!("../www/silks/test1.silk");
        let mp3 = decode_silk_to_mp3(silk, 24000, 64).expect("decode mp3 failed");
        assert!(mp3.len() > 100);
        assert!(decode_silk_to_mp3(silk, 24000, 999).is_err());
        if let Ok(path) = std::env::var("SILKDECODER_MP3_DUMP") {
            std::fs::write(path, &mp3).expect("dump mp3 failed");
        }
    }
}

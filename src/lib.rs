use std::ffi::c_void;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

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
}

/// 核心解码逻辑：同时供 wasm 与 JNI 调用
fn decode_silk_to_wav(silk_bytes: &[u8], sample_rate: u32) -> Result<Vec<u8>, String> {
    let sr = if sample_rate == 0 { 24000 } else { sample_rate };

    // 1. 兼容微信/QQ 语音：剥离首字节 0x02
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

    // 2. 在 Rust 堆上分配解码器状态内存（零 C malloc）
    let mut dec_size: i32 = 0;
    let ret = unsafe { SKP_Silk_SDK_Get_Decoder_Size(&mut dec_size) };
    if ret != 0 || dec_size <= 0 {
        return Err("获取 SILK 解码器状态大小失败".to_string());
    }

    let mut dec_state = vec![0u8; dec_size as usize];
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

    // 3. 逐帧解码为 16-bit PCM
    let mut pcm_samples: Vec<i16> = Vec::with_capacity(sr as usize * 5);
    let mut frame_buf = [0i16; 2048]; // 足够容纳 20ms @ 48kHz 单帧

    while cursor.len() >= 2 {
        let n_bytes = i16::from_le_bytes([cursor[0], cursor[1]]);
        cursor = &cursor[2..];

        // 0xFFFF (-1) 为标准 SILK 结束标记
        if n_bytes < 0 {
            break;
        }
        let n_bytes_usize = n_bytes as usize;
        if n_bytes_usize > cursor.len() {
            break; // 容错：处理微信语音末尾截断
        }

        let packet = &cursor[..n_bytes_usize];
        cursor = &cursor[n_bytes_usize..];

        loop {
            let mut n_samples_out: i16 = 0;
            let ret = unsafe {
                SKP_Silk_SDK_Decode(
                    dec_state.as_mut_ptr() as *mut c_void,
                    &mut dec_control,
                    0, // lost_flag = 0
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

    // 4. 封装 44 字节标准 WAV 头 + PCM (s16le, 单声道)
    Ok(encode_wav(&pcm_samples, sr))
}

/// 将 .silk (含微信/QQ 0x02 魔改头) 解码并封装为 .wav 字节流（浏览器 WASM 入口）
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn silk_to_wav(silk_bytes: &[u8], sample_rate: u32) -> Result<Vec<u8>, JsValue> {
    decode_silk_to_wav(silk_bytes, sample_rate).map_err(|e| JsValue::from_str(&e))
}

/// JNI 入口：对应 Java 的 org.silkdecoder.SilkDecoder.silkToWav(byte[], int)
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_silkdecoder_SilkDecoder_silkToWav<'caller>(
    mut env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    input: jni::objects::JByteArray<'caller>,
    sample_rate: jni::sys::jint,
) -> jni::sys::jbyteArray {
    use jni::objects::JByteArray;
    use jni::strings::JNIString;
    use jni::Outcome;

    let outcome = env
        .with_env(|env| -> jni::errors::Result<jni::sys::jbyteArray> {
            let silk_bytes = env.convert_byte_array(input)?;
            match decode_silk_to_wav(&silk_bytes, sample_rate as u32) {
                Ok(wav) => {
                    let arr: JByteArray<'_> = env.byte_array_from_slice(&wav)?;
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

fn encode_wav(pcm: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_size = (pcm.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_size as usize);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    // fmt chunk
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());          // Subchunk1Size (PCM)
    wav.extend_from_slice(&1u16.to_le_bytes());           // AudioFormat (1 = PCM)
    wav.extend_from_slice(&1u16.to_le_bytes());           // NumChannels (1 = Mono)
    wav.extend_from_slice(&sample_rate.to_le_bytes());    // SampleRate
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // ByteRate
    wav.extend_from_slice(&2u16.to_le_bytes());           // BlockAlign
    wav.extend_from_slice(&16u16.to_le_bytes());          // BitsPerSample

    // data chunk
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());

    for &sample in pcm {
        wav.extend_from_slice(&sample.to_le_bytes());
    }

    wav
}

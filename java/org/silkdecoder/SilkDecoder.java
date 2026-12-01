package org.silkdecoder;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.util.Locale;

public final class SilkDecoder {
    private static volatile boolean loaded;

    static {
        loadLibrary("silk_wasm");
    }

    /**
     * 将 SILK v3 字节流解码为 WAV 字节流。
     *
     * @param silkBytes  含可选 0x02 头与 #!SILK_V3 头的文件内容
     * @param sampleRate 输出采样率，微信/QQ 语音通常为 24000
     * @return 44 字节 WAV 头 + s16le 单声道 PCM
     * @throws IllegalArgumentException 输入不是合法的 SILK v3 数据
     */
    public static native byte[] silkToWav(byte[] silkBytes, int sampleRate);

    /**
     * 将 SILK v3 字节流解码并编码为 MP3 字节流。
     *
     * @param silkBytes    含可选 0x02 头与 #!SILK_V3 头的文件内容
     * @param sampleRate   输出采样率，微信/QQ 语音通常为 24000
     * @param bitrateKbps  MP3 码率，0 表示使用默认 64 kbps
     * @return MP3 帧数据
     * @throws IllegalArgumentException 输入不是合法的 SILK v3 数据
     */
    public static native byte[] silkToMp3(byte[] silkBytes, int sampleRate, int bitrateKbps);

    /** 线程安全地加载 native 库，重复调用不会重复加载。 */
    private static synchronized void loadLibrary(String libraryName) {
        if (loaded) {
            return;
        }

        try {
            System.loadLibrary(libraryName);
            loaded = true;
            return;
        } catch (UnsatisfiedLinkError ignored) {
            // 继续尝试从 classpath 资源加载
        }

        String resource = resolveResource(libraryName);
        try (InputStream in = SilkDecoder.class.getResourceAsStream(resource)) {
            if (in == null) {
                throw new UnsatisfiedLinkError(
                        "找不到 native 库：请先尝试 System.loadLibrary(\"" + libraryName + "\")，"
                                + "或在 classpath 中放置 " + resource + "，或设置 -Djava.library.path");
            }

            String fileName = resource.substring(resource.lastIndexOf('/') + 1);
            Path dir = Files.createTempDirectory("silkwasm-");
            Path lib = dir.resolve(fileName);
            Files.copy(in, lib, StandardCopyOption.REPLACE_EXISTING);
            lib.toFile().deleteOnExit();
            dir.toFile().deleteOnExit();

            System.load(lib.toAbsolutePath().toString());
            loaded = true;
        } catch (IOException e) {
            throw new UnsatisfiedLinkError("解压 native 库失败: " + e.getMessage());
        }
    }

    private static String resolveResource(String libraryName) {
        String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
        String arch = System.getProperty("os.arch", "").toLowerCase(Locale.ROOT);

        if ("amd64".equals(arch) || "x86_64".equals(arch)) {
            arch = "x86_64";
        } else if ("aarch64".equals(arch) || "arm64".equals(arch)) {
            arch = "aarch64";
        } else if ("x86".equals(arch) || (arch.startsWith("i") && arch.endsWith("86"))) {
            arch = "x86";
        }

        String platform;
        String fileName;
        if (os.contains("win")) {
            platform = "windows-" + arch;
            fileName = libraryName + ".dll";
        } else if (os.contains("mac") || os.contains("darwin")) {
            platform = "darwin-" + arch;
            fileName = "lib" + libraryName + ".dylib";
        } else if (os.contains("linux")) {
            platform = "linux-" + arch;
            fileName = "lib" + libraryName + ".so";
        } else {
            throw new UnsatisfiedLinkError("不支持的操作系统: " + os + " / " + arch);
        }

        return "/native/" + platform + "/" + fileName;
    }

    public static void main(String[] args) throws IOException {
        if (args.length < 2) {
            System.err.println("用法: java -jar silkdecoder.jar <input.silk> <output.wav|output.mp3> "
                    + "[sampleRate(Default:24000)] [bitrateKbps(Default:64)]");
            System.out.println("Example:\n    java -jar silkdecoder.jar input.silk output.mp3 24000 64\n" +
                    "    java -jar silkdecoder.jar input.silk output.wav 24000\n");
            return;
        }

        int sampleRate = args.length >= 3 ? Integer.parseInt(args[2]) : 24000;
        int bitrateKbps = args.length >= 4 ? Integer.parseInt(args[3]) : 64;
        Path input = Paths.get(args[0]);
        Path output = Paths.get(args[1]);

        byte[] silkBytes = Files.readAllBytes(input);
        byte[] result = output.toString().toLowerCase(Locale.ROOT).endsWith(".mp3")
                ? silkToMp3(silkBytes, sampleRate, bitrateKbps)
                : silkToWav(silkBytes, sampleRate);

        Files.write(output, result);
        System.out.printf("已写出 %d 字节到 %s%n", result.length, output);
    }
}

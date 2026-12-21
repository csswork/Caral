# R8 规则（发布版开启了代码压缩与资源裁剪，见 build.gradle.kts）。
#
# UniFFI 生成的 Kotlin 绑定（uniffi.*）通过 JNA 调用 libcaral_ffi.so，JNA 靠反射工作：
# - Library 接口的方法名就是 Rust 导出的函数名（动态代理按名字查找原生符号）；
# - Structure 按 @FieldOrder 里的字段名反射读写字段；
# - Callback 接口靠反射找到回调方法。
# 改名或删掉任何一个都会在运行时报错（而不是编译时），所以整包保留。
-keep class com.sun.jna.** { *; }
-keep class * extends com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class uniffi.** { *; }
# JNA 里引用了桌面 Java 的 AWT，安卓上没有，也用不到
-dontwarn java.awt.**

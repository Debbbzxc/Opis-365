# Preserve generic signatures, annotations, and inner/enclosing class metadata for R8
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod

# JNA (used by UniFFI Kotlin bindings)
-keep class com.sun.jna.** { *; }
-dontwarn com.sun.jna.**
-keepclassmembers class * extends com.sun.jna.Structure { *; }
-keepclassmembers class * extends com.sun.jna.Callback { *; }
-keepclassmembers class * extends com.sun.jna.Union { *; }
-keepclassmembers class * extends com.sun.jna.Structure$ByValue { *; }
-keepclassmembers class * extends com.sun.jna.Structure$ByReference { *; }

# UniFFI generated bindings
-keep class uniffi.opis_core.** { *; }
-dontwarn uniffi.opis_core.**

# kotlinx.serialization & RecentDocument model
-keep class com.opis365.viewer.data.RecentDocument** { *; }
-keep,includedescriptorclasses class com.opis365.viewer.data.RecentDocument$$serializer { *; }
-keepclassmembers class com.opis365.viewer.data.RecentDocument$Companion {
    kotlinx.serialization.KSerializer serializer();
}
-keepclassmembers class kotlinx.serialization.json.** { *; }
-dontwarn kotlinx.serialization.**

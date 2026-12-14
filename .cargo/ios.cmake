# SDL is built by CMake for the device SDK (docs/ios.md): cmake-rs hands this file to CMake for
# aarch64-apple-ios.
set(CMAKE_SYSTEM_NAME iOS)
set(CMAKE_OSX_SYSROOT iphoneos)
set(CMAKE_OSX_ARCHITECTURES arm64)
set(CMAKE_OSX_DEPLOYMENT_TARGET 14.0)

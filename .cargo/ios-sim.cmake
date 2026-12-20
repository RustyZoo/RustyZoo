# SDL is built by CMake, which must target the simulator SDK, not the device one (docs/ios.md).
# cmake-rs hands this file to CMake for aarch64-apple-ios-sim.
set(CMAKE_SYSTEM_NAME iOS)
set(CMAKE_OSX_SYSROOT iphonesimulator)
set(CMAKE_OSX_ARCHITECTURES arm64)
set(CMAKE_OSX_DEPLOYMENT_TARGET 15.0)

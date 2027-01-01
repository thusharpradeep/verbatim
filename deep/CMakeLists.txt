# Builds the deep check program. WHISPER points at whisper.cpp v1.8.3 with the patch applied:
#   git clone --branch v1.8.3 https://github.com/ggml-org/whisper.cpp && git -C whisper.cpp apply ../whisper.cpp-1.8.3-dicow.patch
cmake_minimum_required(VERSION 3.16)
project(deep CXX C)
set(CMAKE_CXX_STANDARD 17)
set(WHISPER "${CMAKE_SOURCE_DIR}/whisper.cpp" CACHE PATH "patched whisper.cpp")
foreach(o WHISPER_BUILD_TESTS WHISPER_BUILD_EXAMPLES WHISPER_BUILD_SERVER BUILD_SHARED_LIBS GGML_NATIVE GGML_OPENMP)
  set(${o} OFF CACHE BOOL "" FORCE)
endforeach()
foreach(o GGML_AVX GGML_AVX2 GGML_FMA GGML_F16C GGML_BMI2)
  set(${o} ON CACHE BOOL "" FORCE)
endforeach()
# cmake -DGGML_VULKAN=ON builds deep-gpu.exe. It needs glslc, the Vulkan headers and an import
# library for vulkan-1.dll (see vulkan-1.def).
add_subdirectory(${WHISPER} whisper)
add_executable(deep deep.cpp)
target_link_libraries(deep PRIVATE whisper)
if(MINGW OR STATIC)
  target_link_options(deep PRIVATE -static -s)
endif()

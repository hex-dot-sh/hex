cmake_minimum_required(VERSION 3.16)
project(made_with_cmake LANGUAGES C CXX)

# What is installed on the computer that builds is not for the target.
find_path(HOST_HEADER zlib.h)
# What is in the SDK of iOS or of Android is.
set(SDK "${CMAKE_OSX_SYSROOT}")
if(ANDROID)
  set(SDK "${CMAKE_SYSROOT}")
endif()
string(FIND "${HOST_HEADER}" "${SDK}/usr/" OF_SDK)
if(SDK AND OF_SDK EQUAL 0)
  unset(HOST_HEADER CACHE)
endif()
if(CMAKE_CROSSCOMPILING AND HOST_HEADER)
  message(FATAL_ERROR "found ${HOST_HEADER}/zlib.h, which is not of ${CMAKE_SYSTEM_NAME}")
endif()

add_library(made_with_cmake STATIC squares.c sum.cpp)
if(WIN32)
  # A library beside it, with what Windows shows of its version.
  enable_language(RC)
  add_library(with_version SHARED squares.c version.rc)
endif()
install(TARGETS made_with_cmake ARCHIVE DESTINATION lib)

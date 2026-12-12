cmake_minimum_required(VERSION 3.16)
project(atlas_qtnpeg LANGUAGES CXX)

if(NOT QTN_PROPERTY_SOURCE OR NOT EXISTS "${QTN_PROPERTY_SOURCE}/PEG/main.cpp")
  message(FATAL_ERROR "Set QTN_PROPERTY_SOURCE to the pinned QtnProperty checkout")
endif()

find_package(Qt5 REQUIRED COMPONENTS Core)
set(CMAKE_AUTOMOC ON)
set(CMAKE_CXX_STANDARD 11)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(peg "${QTN_PROPERTY_SOURCE}/PEG")
if(WIN32)
  set(bison "${QTN_PROPERTY_SOURCE}/bin-win/win_flex/win_bison.exe")
  set(flex "${QTN_PROPERTY_SOURCE}/bin-win/win_flex/win_flex.exe")
  set(flex_args --wincompat)
else()
  find_program(bison bison)
  find_program(flex flex)
  if(NOT bison OR NOT flex)
    message(FATAL_ERROR "Building QtnPEG requires bison and flex")
  endif()
endif()

set(parser_cpp "${CMAKE_CURRENT_BINARY_DIR}/PropertyEnum.parser.cpp")
set(parser_hpp "${CMAKE_CURRENT_BINARY_DIR}/PropertyEnum.parser.hpp")
set(lexer_cpp "${CMAKE_CURRENT_BINARY_DIR}/PropertyEnum.lexer.cpp")
add_custom_command(
  OUTPUT "${parser_cpp}" "${parser_hpp}"
  COMMAND "${bison}" -d -o "${parser_cpp}" "${peg}/PropertyEnum.y"
  DEPENDS "${peg}/PropertyEnum.y"
  VERBATIM)
add_custom_command(
  OUTPUT "${lexer_cpp}"
  COMMAND "${flex}" ${flex_args} -o "${lexer_cpp}" "${peg}/PropertyEnum.l"
  DEPENDS "${peg}/PropertyEnum.l" "${parser_hpp}"
  VERBATIM)

add_executable(QtnPEG
  "${peg}/main.cpp"
  "${peg}/PropertyEnumGenerator.cpp"
  "${peg}/PropertyEnumGenerator.h"
  "${parser_cpp}"
  "${lexer_cpp}")
target_include_directories(QtnPEG PRIVATE "${peg}" "${CMAKE_CURRENT_BINARY_DIR}")
target_link_libraries(QtnPEG PRIVATE Qt5::Core)

cmake_minimum_required(VERSION 3.28...3.30)

include("${CMAKE_CURRENT_SOURCE_DIR}/cmake/common/bootstrap.cmake" NO_POLICY_SCOPE)

project(${_name} VERSION ${_version})

option(ENABLE_FRONTEND_API "Use obs-frontend-api for UI functionality" OFF)
option(ENABLE_QT "Use Qt functionality" OFF)

include(compilerconfig)
include(defaults)
include(helpers)

add_library(${CMAKE_PROJECT_NAME} MODULE)

find_package(libobs REQUIRED)
target_link_libraries(${CMAKE_PROJECT_NAME} PRIVATE OBS::libobs)

if(ENABLE_FRONTEND_API)
  find_package(obs-frontend-api REQUIRED)
  target_link_libraries(${CMAKE_PROJECT_NAME} PRIVATE OBS::obs-frontend-api)
endif()

if(ENABLE_QT)
  find_package(Qt6 COMPONENTS Widgets Core)
  target_link_libraries(${CMAKE_PROJECT_NAME} PRIVATE Qt6::Core Qt6::Widgets)
  target_compile_options(
    ${CMAKE_PROJECT_NAME}
    PRIVATE $<$<C_COMPILER_ID:Clang,AppleClang>:-Wno-quoted-include-in-framework-header -Wno-comma>
  )
  set_target_properties(
    ${CMAKE_PROJECT_NAME}
    PROPERTIES AUTOMOC ON AUTOUIC ON AUTORCC ON
  )
endif()

target_sources(
  ${CMAKE_PROJECT_NAME}
  PRIVATE src/plugin-main.c src/einstellungen.c src/ausgabe.c src/websocket.c src/dock.cpp
          src/schluessel.cpp src/monocypher/monocypher.c
)

# Fremder Code, unverändert: seine Umwandlungen sollen den Bau nicht als Warnung abbrechen
set_source_files_properties(
  src/monocypher/monocypher.c
  PROPERTIES COMPILE_OPTIONS "$<IF:$<C_COMPILER_ID:MSVC>,/wd4244,-w>"
)

set_target_properties_plugin(${CMAKE_PROJECT_NAME} PROPERTIES OUTPUT_NAME ${_name})

# Lizenz und Hinweise auf fremden Code mitliefern
if(APPLE)
  target_sources(${CMAKE_PROJECT_NAME} PRIVATE LICENSE FREMDE-LIZENZEN.txt)
  set_source_files_properties(LICENSE FREMDE-LIZENZEN.txt PROPERTIES MACOSX_PACKAGE_LOCATION Resources)
else()
  install(FILES LICENSE FREMDE-LIZENZEN.txt DESTINATION "${CMAKE_PROJECT_NAME}/data")
endif()

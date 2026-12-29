cmake_minimum_required(VERSION 3.21)
project(recast LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

find_package(Qt6 REQUIRED COMPONENTS Core Gui Network Qml Quick QuickControls2 DBus Test)
find_package(LayerShellQt REQUIRED)

# Everything but main.cpp, shared by the app and the tests, so each source
# compiles once and a new file in src/ needs no line here.
file(GLOB recast_sources CONFIGURE_DEPENDS src/*.cpp src/*.h)
list(REMOVE_ITEM recast_sources ${CMAKE_SOURCE_DIR}/src/main.cpp)
add_library(recast_core STATIC ${recast_sources})
target_include_directories(recast_core PUBLIC src)
target_link_libraries(recast_core PUBLIC
  Qt6::Core Qt6::Gui Qt6::Network Qt6::Qml Qt6::Quick Qt6::QuickControls2 Qt6::DBus LayerShellQt::Interface)
target_compile_options(recast_core PUBLIC -Wall -Wextra)

add_executable(recast src/main.cpp src/resources.qrc)
target_link_libraries(recast PRIVATE recast_core)

# The tests load the real Main.qml, so they carry the resources too.
enable_testing()
add_executable(recast_tests tests/recast_tests.cpp src/resources.qrc)
target_link_libraries(recast_tests PRIVATE recast_core Qt6::Test)
add_test(NAME recast_tests COMMAND recast_tests)
set_tests_properties(recast_tests PROPERTIES ENVIRONMENT QT_QPA_PLATFORM=offscreen)

# `cmake --install build --prefix ~/.local` puts the app in the launcher
# before it is packaged; a package installs the same files under /usr.
include(GNUInstallDirs)
install(TARGETS recast RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES share/recast.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES share/recast.svg DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps)
install(FILES LICENSE DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/recast)

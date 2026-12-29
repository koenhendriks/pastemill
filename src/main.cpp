// recast: paste text, get it converted.

#include <QGuiApplication>
#include <QIcon>
#include <QKeySequence>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QTimer>
#include <QUrl>
#include <QVariant>

#include "backend.h"
#include "instance.h"
#include "textsize.h"
#include "theme.h"
#include "translator.h"
#include "trayicon.h"
#include "windowcontroller.h"

int main(int argc, char *argv[]) {
    QGuiApplication app(argc, argv);
    app.setApplicationName("recast");
    app.setApplicationVersion("0.1.0");

    // Matches the window to recast.desktop, so the compositor (Wayland app_id)
    // and the launcher pick up the installed icon. The compiled-in copy covers
    // a run from build/, and needs qt6-svg's icon engine.
    app.setDesktopFileName("recast");
    app.setWindowIcon(QIcon::fromTheme("recast", QIcon(":/recast.svg")));

    const bool looking = qEnvironmentVariableIsSet("OMARCHY_LOOK_SCREENSHOT");
    // "tray" shows only the icon, "popover" the panel under the bar, and
    // anything else the window.
    const QString command = app.arguments().value(1);
    const bool trayOnly = command == "tray";
    Instance instance;
    if (!looking) {
        if (instance.send(trayOnly || command == "popover" ? command : "open"))
            return 0;
        if (!instance.listen())
            qWarning("recast: couldn't listen at %s, so a second Recast may start", qPrintable(Instance::defaultSocketPath()));
        // The tray icon keeps Recast running with no window open.
        app.setQuitOnLastWindowClosed(false);
    }

    QQuickStyle::setStyle("Material");

    // Installed before anything is translated, and every qsTr() binding is
    // re-evaluated when the Omarchy language changes.
    Translator translator;
    app.installTranslator(&translator);

    Theme theme;
    TextSize textSize;
    Backend backend;
    TrayIcons trayIcons;
    WindowController shell;

    QQmlApplicationEngine engine;
    QObject::connect(&translator, &Translator::changed, &engine, &QQmlEngine::retranslate);
    engine.rootContext()->setContextProperty("translator", &translator);
    engine.rootContext()->setContextProperty("theme", &theme);
    engine.rootContext()->setContextProperty("textSize", &textSize);
    engine.rootContext()->setContextProperty("backend", &backend);
    engine.rootContext()->setContextProperty("trayIcons", &trayIcons);
    engine.rootContext()->setContextProperty("shell", &shell);
    shell.setEngine(&engine);
    if (!trayOnly) {
        if (command == "popover")
            shell.openPopover(false);
        else
            shell.showWindow();
        if (engine.rootObjects().isEmpty())
            return 1;
    }

    if (!looking) {
        QObject::connect(&instance, &Instance::command, &shell, [&shell](const QString &command) {
            if (command == "open")
                shell.showWindow();
            else if (command == "popover")
                shell.togglePopover(false);
        });
        // The tray goes before the engine does; its bindings read the context.
        QObject::connect(&app, &QGuiApplication::aboutToQuit, &shell, &WindowController::destroyTray);
        shell.watchTray();
        // At login this can start ahead of the shell that hosts the tray; give
        // it time, but don't linger unseen on a desktop without one.
        if (trayOnly)
            QTimer::singleShot(60000, &shell, [&shell] {
                if (shell.trayAvailable() || shell.windowVisible())
                    return;
                qWarning("recast: there's no system tray to show Recast in");
                shell.quit();
            });
    }

    // `omarchy agent look app` runs the app offscreen with these set, to see
    // the window without a display: size it to OMARCHY_LOOK_SIZE when given,
    // press the keys in OMARCHY_LOOK_KEYS through the window's Shortcuts,
    // save it once it has settled, and quit.
    if (const QString shot = qEnvironmentVariable("OMARCHY_LOOK_SCREENSHOT"); !shot.isEmpty()) {
        const QStringList size = qEnvironmentVariable("OMARCHY_LOOK_SIZE").split('x');
        if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst()); window && size.size() == 2)
            window->resize(size[0].toInt(), size[1].toInt());
        // Shortcuts can't type, so the text to convert comes in on its own.
        if (const QString input = qEnvironmentVariable("RECAST_LOOK_INPUT"); !input.isEmpty())
            QMetaObject::invokeMethod(engine.rootObjects().constFirst(), "replaceInput", QVariant(input));
        const QStringList keys = qEnvironmentVariable("OMARCHY_LOOK_KEYS").split(' ', Qt::SkipEmptyParts);
        for (int i = 0; i < keys.size(); ++i) {
            QTimer::singleShot(800 + i * 300, &app, [&engine, key = QKeySequence(keys[i])] {
                for (QObject *shortcut : engine.rootObjects().constFirst()->findChildren<QObject *>()) {
                    if (qstrcmp(shortcut->metaObject()->className(), "QQuickShortcut") == 0
                        && shortcut->property("enabled").toBool()
                        && QKeySequence(shortcut->property("sequence").toString()) == key) {
                        QMetaObject::invokeMethod(shortcut, "activated");
                        break;
                    }
                }
            });
        }
        const int delay = qEnvironmentVariableIsSet("OMARCHY_LOOK_DELAY_MS") ? qEnvironmentVariableIntValue("OMARCHY_LOOK_DELAY_MS") : 1500;
        QTimer::singleShot(800 + keys.size() * 300 + delay, &app, [&engine, shot] {
            if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst()))
                window->grabWindow().save(shot);
            QCoreApplication::quit();
        });
    }

    return app.exec();
}

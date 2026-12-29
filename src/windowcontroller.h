#pragma once

#include <LayerShellQt/Window>
#include <QMargins>
#include <QObject>
#include <QPointer>
#include <QProcess>
#include <QRect>
#include <QTimer>

class QDBusServiceWatcher;
class QQmlApplicationEngine;
class QQuickWindow;

// Owns the two shapes Recast takes, one at a time: an ordinary window, and a
// popover that hangs from the bar over the other windows. Each is loaded the
// first time it's asked for and hides instead of quitting while there's a
// tray; the app quits when the last way to reach it goes away.
class WindowController : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool trayAvailable READ trayAvailable WRITE setTrayAvailable NOTIFY trayAvailableChanged)
    Q_PROPERTY(bool windowVisible READ windowVisible NOTIFY windowVisibleChanged)

public:
    explicit WindowController(QQmlApplicationEngine *engine = nullptr, QObject *parent = nullptr,
                              const QString &hyprctl = "hyprctl");

    // Set after construction: the controller must outlive the engine, whose
    // bindings read it while the engine tears down.
    void setEngine(QQmlApplicationEngine *engine) { m_engine = engine; }

    bool trayAvailable() const { return m_trayAvailable; }
    void setTrayAvailable(bool available);
    bool windowVisible() const;

    Q_INVOKABLE void showWindow();
    // At the pointer when the tray icon was clicked, since a tray never says
    // where its icons are; otherwise in the middle of the active screen's top.
    // With the ordinary window open, that comes forward instead.
    Q_INVOKABLE void openPopover(bool atPointer);
    Q_INVOKABLE void togglePopover(bool atPointer);
    Q_INVOKABLE void hideWindow();
    Q_INVOKABLE void quit();

    // Creates the tray icon once a tray host is up, and again after it
    // restarts. Qt checks for a host once per process and remembers the
    // answer, so the icon must not exist before the host does: at login Recast
    // can start ahead of the shell that hosts the tray.
    void watchTray();
    void destroyTray();
    static bool trayHostRegistered();

    struct Placement {
        LayerShellQt::Window::Anchors anchors;
        QMargins margins;
    };
    // Against the screen edge nearest the pointer, where the bar is, and
    // centered on the pointer as far as the screen allows.
    static Placement placeNear(const QPoint &pointer, const QRect &screen, const QSize &size);

signals:
    void trayAvailableChanged();
    void windowVisibleChanged();

private:
    QQmlApplicationEngine *m_engine;
    void createTray();
    QQuickWindow *load(bool popover);
    void showPopover(const QPoint *pointer);
    // Hides the other shape, and returns the text in it.
    QString take(QQuickWindow *from);

    QPointer<QQuickWindow> m_window;
    QPointer<QQuickWindow> m_popover;
    QString m_hyprctl;
    QProcess m_pointerQuery;
    QTimer m_release;
    QPointer<QObject> m_tray;
    QDBusServiceWatcher *m_trayWatcher = nullptr;
    QTimer m_hostPoll;
    bool m_trayAvailable = false;
};

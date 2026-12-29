#include "windowcontroller.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusServiceWatcher>
#include <QDBusVariant>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQuickWindow>
#include <QScreen>

static const QString WatcherService = "org.kde.StatusNotifierWatcher";

// Between the popover and the bar, and the sides of the screen.
static constexpr int Gap = 6;

WindowController::WindowController(QQmlApplicationEngine *engine, QObject *parent, const QString &hyprctl)
    : QObject(parent), m_engine(engine), m_hyprctl(hyprctl) {
    connect(&m_pointerQuery, &QProcess::finished, this, [this] {
        const QJsonObject at = QJsonDocument::fromJson(m_pointerQuery.readAllStandardOutput()).object();
        const QPoint pointer(at.value("x").toInt(), at.value("y").toInt());
        showPopover(at.contains("x") && at.contains("y") ? &pointer : nullptr);
    });
    m_release.setSingleShot(true);
    connect(&m_release, &QTimer::timeout, this, [this] {
        if (!m_popover)
            return;
        LayerShellQt::Window::get(m_popover)->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityOnDemand);
        // The change only counts with the next frame.
        m_popover->requestUpdate();
    });
    connect(&m_pointerQuery, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            showPopover(nullptr);
    });
}

void WindowController::setTrayAvailable(bool available) {
    if (available == m_trayAvailable)
        return;
    m_trayAvailable = available;
    emit trayAvailableChanged();
    // Without a tray, a hidden window would leave Recast running with no way back.
    if (!available && !windowVisible() && (m_window || m_popover))
        quit();
}

bool WindowController::windowVisible() const {
    return (m_window && m_window->isVisible()) || (m_popover && m_popover->isVisible());
}

QQuickWindow *WindowController::load(bool popover) {
    if (!m_engine)
        return nullptr;
    const qsizetype before = m_engine->rootObjects().size();
    m_engine->setInitialProperties({{"popover", popover}});
    m_engine->load(QUrl("qrc:/Main.qml"));
    if (m_engine->rootObjects().size() == before)
        return nullptr;
    auto *window = qobject_cast<QQuickWindow *>(m_engine->rootObjects().constLast());
    if (!window)
        return nullptr;
    connect(window, &QWindow::visibleChanged, this, [this] {
        emit windowVisibleChanged();
        // Later, since moving from one shape to the other hides both a moment.
        QMetaObject::invokeMethod(this, [this] {
            if (!windowVisible() && !m_trayAvailable)
                quit();
        }, Qt::QueuedConnection);
    });
    return window;
}

QString WindowController::take(QQuickWindow *from) {
    if (!from || !from->isVisible())
        return {};
    const QString text = from->property("inputText").toString();
    from->hide();
    return text;
}

void WindowController::showWindow() {
    if (!m_window)
        m_window = load(false);
    if (!m_window)
        return;
    const QString text = take(m_popover);
    m_window->show();
    m_window->raise();
    m_window->requestActivate();
    if (!text.isEmpty())
        QMetaObject::invokeMethod(m_window, "replaceInput", QVariant(text));
}

void WindowController::openPopover(bool atPointer) {
    if (m_window && m_window->isVisible()) {
        showWindow();
        return;
    }
    if (windowVisible() || m_pointerQuery.state() != QProcess::NotRunning)
        return;
    if (atPointer)
        m_pointerQuery.start(m_hyprctl, {"cursorpos", "-j"});
    else
        showPopover(nullptr);
}

void WindowController::togglePopover(bool atPointer) {
    if (m_popover && m_popover->isVisible())
        hideWindow();
    else
        openPopover(atPointer);
}

WindowController::Placement WindowController::placeNear(const QPoint &pointer, const QRect &screen, const QSize &size) {
    using Layer = LayerShellQt::Window;
    const QPoint at = pointer - screen.topLeft();
    const int x = qMax(Gap, qMin(at.x() - size.width() / 2, screen.width() - size.width() - Gap));
    const int y = qMax(Gap, qMin(at.y() - size.height() / 2, screen.height() - size.height() - Gap));
    const int right = screen.width() - at.x(), bottom = screen.height() - at.y();
    const int nearest = qMin(qMin(at.x(), right), qMin(at.y(), bottom));
    if (nearest == at.y())
        return {Layer::Anchors(Layer::AnchorTop) | Layer::AnchorLeft, {x, Gap, 0, 0}};
    if (nearest == bottom)
        return {Layer::Anchors(Layer::AnchorBottom) | Layer::AnchorLeft, {x, 0, 0, Gap}};
    if (nearest == at.x())
        return {Layer::Anchors(Layer::AnchorLeft) | Layer::AnchorTop, {Gap, y, 0, 0}};
    return {Layer::Anchors(Layer::AnchorRight) | Layer::AnchorTop, {0, y, Gap, 0}};
}

void WindowController::showPopover(const QPoint *pointer) {
    if (!m_popover && (m_popover = load(true)))
        connect(m_popover, &QWindow::activeChanged, this, [this] {
            if (m_popover->isActive() && m_release.isActive())
                m_release.start(75);
        });
    if (!m_popover)
        return;
    // Only Wayland has layers; anywhere else, like the tests, it's a window.
    if (QGuiApplication::platformName().startsWith("wayland")) {
        using Layer = LayerShellQt::Window;
        Layer *layer = Layer::get(m_popover);
        layer->setLayer(Layer::LayerTop);
        layer->setScope("recast-popover");
        // Exclusive only until it has the keyboard, which an on-demand layer
        // isn't given when it opens. Staying exclusive would keep the windows
        // below from taking clicks and keys while the popover is up. Omarchy's
        // own panels (KeyboardPanel.qml) do the same, with the same pause.
        layer->setKeyboardInteractivity(Layer::KeyboardInteractivityExclusive);
        m_release.start(1000);
        QScreen *screen = pointer ? QGuiApplication::screenAt(*pointer) : nullptr;
        if (screen) {
            const Placement place = placeNear(*pointer, screen->geometry(), m_popover->size());
            layer->setScreen(screen);
            layer->setAnchors(place.anchors);
            layer->setMargins(place.margins);
        } else {
            layer->setWantsToBeOnActiveScreen(true);
            layer->setAnchors(Layer::AnchorTop);
            layer->setMargins({0, Gap, 0, 0});
        }
    }
    m_popover->show();
}

void WindowController::hideWindow() {
    if (!m_trayAvailable) {
        quit();
        return;
    }
    for (QQuickWindow *window : {m_window.data(), m_popover.data()})
        if (window)
            window->hide();
}

void WindowController::quit() {
    // Not quit(): in Qt 6 that first asks every window to close, and the
    // window refuses so that closing it only hides it to the tray.
    QCoreApplication::exit(0);
}

// The same question Qt asks before it will make a tray icon.
bool WindowController::trayHostRegistered() {
    QDBusMessage message = QDBusMessage::createMethodCall(WatcherService, "/StatusNotifierWatcher",
                                                          "org.freedesktop.DBus.Properties", "Get");
    message << WatcherService << "IsStatusNotifierHostRegistered";
    const QDBusMessage reply = QDBusConnection::sessionBus().call(message, QDBus::Block, 1000);
    return reply.type() == QDBusMessage::ReplyMessage
        && reply.arguments().value(0).value<QDBusVariant>().variant().toBool();
}

void WindowController::watchTray() {
    if (m_trayWatcher)
        return;
    m_trayWatcher = new QDBusServiceWatcher(WatcherService, QDBusConnection::sessionBus(),
                                            QDBusServiceWatcher::WatchForRegistration
                                                | QDBusServiceWatcher::WatchForUnregistration,
                                            this);
    // A host registers itself a moment after its watcher appears, so a new
    // watcher starts the poll rather than the icon.
    connect(m_trayWatcher, &QDBusServiceWatcher::serviceRegistered, this, [this] { m_hostPoll.start(); });
    // A restarted shell doesn't know the old icon; it registers again with
    // the new one. Recast keeps running meanwhile, as if the tray were there.
    connect(m_trayWatcher, &QDBusServiceWatcher::serviceUnregistered, this, [this] {
        destroyTray();
        m_hostPoll.start();
    });
    m_hostPoll.setInterval(1000);
    connect(&m_hostPoll, &QTimer::timeout, this, [this] {
        if (!m_tray && trayHostRegistered())
            createTray();
        if (m_tray)
            m_hostPoll.stop();
    });
    if (trayHostRegistered())
        createTray();
    else
        m_hostPoll.start();
}

void WindowController::createTray() {
    if (m_tray || !m_engine)
        return;
    QQmlComponent component(m_engine, QUrl("qrc:/Tray.qml"));
    QObject *tray = component.create(m_engine->rootContext());
    if (!tray) {
        qWarning("recast: couldn't create the tray icon: %s", qPrintable(component.errorString()));
        return;
    }
    m_tray = tray;
}

void WindowController::destroyTray() {
    delete m_tray;
}

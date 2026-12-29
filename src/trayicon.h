#pragma once

#include <QObject>
#include <QUrl>

// Draws the tray icon in the theme's accent and saves it where the tray can
// load it. A tray icon is exported to the panel as an image, so following a
// theme switch means drawing a new one.
class TrayIcons : public QObject {
    Q_OBJECT

public:
    explicit TrayIcons(const QString &directory = {}, QObject *parent = nullptr);

    // The file name carries the color, so a change is a new URL and the tray
    // reloads it.
    Q_INVOKABLE QUrl source(const QColor &color) const;

private:
    QString m_directory;
};

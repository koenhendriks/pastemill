#include "trayicon.h"

#include <QColor>
#include <QDir>
#include <QFileInfo>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QStandardPaths>

TrayIcons::TrayIcons(const QString &directory, QObject *parent) : QObject(parent), m_directory(directory) {
    if (m_directory.isEmpty()) {
        const QString runtime = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
        m_directory = (runtime.isEmpty() ? QDir::tempPath() : runtime) + "/recast";
    }
}

QUrl TrayIcons::source(const QColor &color) const {
    // Icons outlive the process in the runtime directory, so the number in
    // the name changes whenever the drawing does.
    const QString path = QString("%1/tray1-%2.png").arg(m_directory, color.name().mid(1));
    if (QFileInfo::exists(path))
        return QUrl::fromLocalFile(path);

    // Drawn at 64 px on a transparent square; the panel scales it down, so
    // the strokes are heavier than the app icon's.
    QImage image(64, 64, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(QPen(color, 6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));

    QPainterPath brace(QPointF(18, 6));
    brace.cubicTo(11, 6, 10, 10, 10, 15);
    brace.lineTo(10, 22);
    brace.cubicTo(10, 28, 8, 32, 4, 32);
    brace.cubicTo(8, 32, 10, 36, 10, 42);
    brace.lineTo(10, 49);
    brace.cubicTo(10, 54, 11, 58, 18, 58);
    painter.drawPath(brace);
    painter.drawPath(QTransform(-1, 0, 0, 1, 64, 0).map(brace));
    painter.drawLine(QPointF(21, 32), QPointF(42, 32));
    painter.drawPolyline(QPolygonF{{33, 22}, {43, 32}, {33, 42}});
    painter.end();

    QDir().mkpath(m_directory);
    if (!image.save(path))
        return {};
    return QUrl::fromLocalFile(path);
}

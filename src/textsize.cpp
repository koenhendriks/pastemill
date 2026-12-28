#include "textsize.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QRegularExpression>

namespace {

int readBaseSize(const QString &path) {
    static const QRegularExpression section("^\\s*\\[\\s*([^\\]]*?)\\s*\\]");
    static const QRegularExpression size("^\\s*base-size\\s*=\\s*[\"']?([0-9]+)");
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return 0;
    bool font = false;
    for (const QString &line : QString::fromUtf8(file.readAll()).split('\n')) {
        if (const auto match = section.match(line); match.hasMatch())
            font = match.captured(1) == "font";
        else if (const auto value = size.match(line); font && value.hasMatch())
            return value.captured(1).toInt();
    }
    return 0;
}

} // namespace

TextSize::TextSize(const QStringList &files, QObject *parent) : QObject(parent), m_files(files) {
    if (m_files.isEmpty())
        m_files = {QDir::homePath() + "/.config/omarchy/shell.toml",
                   QDir::homePath() + "/.local/state/omarchy/current/theme/shell.toml"};
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, &TextSize::reload);
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, &TextSize::reload);
    reload();
}

void TextSize::reload() {
    // Files and theme directories are replaced rather than edited, which drops
    // their watch, so each reload arms them and the directories above again.
    int size = 0;
    for (const QString &path : m_files) {
        const QString folder = QFileInfo(path).path();
        for (const QString &watch : {path, folder, QFileInfo(folder).path()})
            if (QFileInfo::exists(watch) && !m_watcher.files().contains(watch) && !m_watcher.directories().contains(watch))
                m_watcher.addPath(watch);
        if (size == 0)
            size = readBaseSize(path);
    }
    size = size ? qBound(8, size, 32) : 12;
    if (size == m_size)
        return;
    m_size = size;
    emit changed();
}

#pragma once

#include <QFileSystemWatcher>
#include <QObject>
#include <QStringList>

// The desktop's text size, as `omarchy display text size` sets it: [font]
// base-size in the user's shell.toml, over the theme's own, over 12.
class TextSize : public QObject {
    Q_OBJECT
    Q_PROPERTY(qreal scale READ scale NOTIFY changed)

public:
    // Tests pass their own files, the one that wins first.
    explicit TextSize(const QStringList &files = {}, QObject *parent = nullptr);

    qreal scale() const { return m_size / 12.0; }

signals:
    void changed();

private:
    void reload();

    QStringList m_files;
    QFileSystemWatcher m_watcher;
    int m_size = 12;
};

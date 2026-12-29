import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

ApplicationWindow {
    id: win
    // The panel under the tray, rather than an ordinary window. It has no
    // compositor border, so it draws its own.
    property bool popover: false
    readonly property string inputText: backend.input
    width: popover ? 780 : 1080
    height: popover ? 560 : 720
    minimumWidth: 720
    minimumHeight: 480
    // Shown by the WindowController, once it knows where.
    visible: false
    title: "Recast"
    color: popover ? "transparent" : theme.background
    background: Rectangle {
        color: theme.background
        border.width: win.popover ? 1 : 0
        border.color: theme.accent
        radius: win.popover ? theme.radius : 0
    }
    font.pixelSize: textPixels

    Material.theme: theme.light ? Material.Light : Material.Dark
    Material.accent: theme.accent
    Material.background: theme.background
    Material.foreground: theme.foreground

    readonly property bool rightToLeft: Qt.application.layoutDirection === Qt.RightToLeft
    readonly property int textPixels: Math.round(14 * textSize.scale)
    readonly property int smallPixels: Math.round(12 * textSize.scale)
    // Many themes' own muted color is meant for lines and is too faint to read.
    readonly property color quiet: Qt.alpha(theme.foreground, 0.7)
    readonly property color line: theme.colors.selection || Qt.alpha(theme.foreground, 0.2)

    readonly property var tools: [
        { id: "format", name: qsTr("Format"), modes: [qsTr("Tidy"), qsTr("Minify")], hint: qsTr("Paste JSON, YAML, TOML, XML, HTML, CSS, SQL, or code") },
        { id: "base64", name: "Base64", modes: [qsTr("Encode"), qsTr("Decode")], hint: qsTr("Paste text or Base64") },
        { id: "url", name: "URL", modes: [qsTr("Encode"), qsTr("Decode")], hint: qsTr("Paste text or an encoded URL") },
        { id: "jwt", name: "JWT", modes: [], hint: qsTr("Paste a token") },
        { id: "time", name: qsTr("Time"), modes: [], hint: qsTr("Paste a Unix time or a date, or type now") },
        { id: "hash", name: qsTr("Hash"), modes: [], hint: qsTr("Paste the text to hash") },
        { id: "uuid", name: "UUID", modes: [qsTr("Random"), qsTr("Time-ordered")], hint: "" }
    ]
    readonly property var languages: [
        { id: "auto", name: qsTr("Detect language"), also: "auto" },
        { id: "json", name: "JSON", also: "json5 jsonc" }, { id: "yaml", name: "YAML", also: "yml" },
        { id: "toml", name: "TOML", also: "" }, { id: "xml", name: "XML", also: "svg rss" },
        { id: "html", name: "HTML", also: "htm" }, { id: "css", name: "CSS", also: "" },
        { id: "sql", name: "SQL", also: "mysql postgres sqlite" }, { id: "shell", name: "Shell", also: "sh bash env" },
        { id: "js", name: "JavaScript", also: "js jsx ts tsx typescript" }, { id: "php", name: "PHP", also: "" },
        { id: "graphql", name: "GraphQL", also: "gql" }, { id: "markdown", name: "Markdown", also: "md" }
    ]
    readonly property int toolIndex: tools.findIndex(tool => tool.id === backend.tool)
    readonly property var tool: tools[toolIndex]
    readonly property bool generates: backend.tool === "uuid"
    readonly property bool hasResult: backend.output !== "" || backend.rows.length > 0

    function pick(index) {
        backend.tool = tools[(index + tools.length) % tools.length].id
        focusTool()
    }
    function focusTool() {
        if (generates) {
            amount.forceActiveFocus()
            amount.selectAll()
        } else {
            input.forceActiveFocus()
        }
    }
    // What starts with the search goes before what only contains it.
    function findLanguages(search) {
        const wanted = search.trim().toLowerCase()
        const names = each => [each.name.toLowerCase(), ...each.also.split(" ")]
        const starts = languages.filter(each => names(each).some(name => name.startsWith(wanted)))
        return starts.concat(languages.filter(each => !starts.includes(each) && names(each).some(name => name.includes(wanted))))
    }
    function switchMode() {
        if (tool.modes.length > 0)
            backend.mode = 1 - backend.mode
    }
    // Through the cursor rather than `text`, so Ctrl+Z brings the old input back.
    function replaceInput(text) {
        input.selectAll()
        input.remove(0, input.length)
        input.insert(0, text)
        input.forceActiveFocus()
    }
    function useResult() {
        const text = backend.resultText(rows.currentIndex)
        if (text === "" || backend.busy)
            return
        replaceInput(text)
        if (backend.tool === "base64" || backend.tool === "url")
            switchMode()
    }

    Shortcut { sequence: "Ctrl+1"; onActivated: win.pick(0) }
    Shortcut { sequence: "Ctrl+2"; onActivated: win.pick(1) }
    Shortcut { sequence: "Ctrl+3"; onActivated: win.pick(2) }
    Shortcut { sequence: "Ctrl+4"; onActivated: win.pick(3) }
    Shortcut { sequence: "Ctrl+5"; onActivated: win.pick(4) }
    Shortcut { sequence: "Ctrl+6"; onActivated: win.pick(5) }
    Shortcut { sequence: "Ctrl+7"; onActivated: win.pick(6) }
    Shortcut { sequence: "Ctrl+Tab"; onActivated: win.pick(win.toolIndex + 1) }
    Shortcut { sequence: "Ctrl+Shift+Tab"; onActivated: win.pick(win.toolIndex - 1) }
    Shortcut { sequence: "Ctrl+M"; onActivated: win.switchMode() }
    Shortcut {
        sequence: "Ctrl+E"
        enabled: backend.tool === "format"
        onActivated: picker.opened ? picker.close() : picker.open()
    }
    Shortcut { sequence: "Ctrl+Return"; onActivated: backend.copy(Math.max(0, rows.currentIndex)) }
    Shortcut { sequence: "Ctrl+Shift+Return"; enabled: win.generates; onActivated: backend.copyAll() }
    Shortcut { sequence: "Ctrl+Up"; onActivated: rows.pick(rows.currentIndex - 1) }
    Shortcut { sequence: "Ctrl+Down"; onActivated: rows.pick(rows.currentIndex + 1) }
    Shortcut { sequence: "Ctrl+I"; enabled: !win.generates; onActivated: win.useResult() }
    Shortcut { sequence: "Ctrl+G"; enabled: win.generates; onActivated: backend.regenerate() }
    Shortcut { sequence: "Ctrl+L"; enabled: !win.generates; onActivated: win.replaceInput("") }
    Shortcut { sequence: "F1"; onActivated: help.opened ? help.close() : help.open() }
    Shortcut { sequence: "Ctrl+?"; onActivated: help.opened ? help.close() : help.open() }
    Shortcut { sequence: "Ctrl+Q"; onActivated: shell.quit() }
    // Only when no list is open over it, which Escape closes first.
    Shortcut { sequence: "Escape"; enabled: win.popover && !help.visible && !picker.visible; onActivated: win.close() }
    Shortcut { sequence: "Ctrl+W"; onActivated: win.close() }

    Connections {
        target: translator
        function onChanged() { backend.retranslate() }
    }
    Connections {
        target: backend
        function onCopied() { copiedFor.restart() }
        function onToolChanged() { picker.close(); rows.pick(0); copiedFor.stop() }
        function onResultChanged() { copiedFor.stop() }
    }
    onClosing: close => {
        close.accepted = false
        shell.hideWindow()
    }
    // Hidden in the tray, the app outlives its window, but what was pasted
    // doesn't: it can be a token or a password. Setting `text` also drops the
    // undo history.
    onVisibleChanged: {
        if (visible) {
            focusTool()
        } else {
            help.close()
            picker.close()
            input.text = ""
            backend.amount = 4
        }
    }
    Timer { id: copiedFor; interval: 1800 }

    component Plain: Button {
        id: plain
        flat: true
        focusPolicy: Qt.NoFocus
        Material.roundedScale: theme.radius
        font.pixelSize: win.textPixels
        font.capitalization: Font.MixedCase
        contentItem: Label {
            text: plain.text
            font: plain.font
            color: plain.highlighted ? theme.accentForeground : theme.foreground
            opacity: plain.enabled ? 1 : 0.4
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            implicitHeight: 36
            radius: theme.radius
            color: plain.highlighted ? theme.accent : plain.hovered ? win.line : "transparent"
            opacity: plain.enabled ? 1 : 0.4
            border.color: plain.highlighted ? theme.accent : win.line
        }
    }

    component Pane: Rectangle {
        color: theme.colors.lighter_background || theme.background
        border.color: win.line
        radius: theme.radius
    }

    Item {
        anchors.fill: parent
        LayoutMirroring.enabled: win.rightToLeft
        LayoutMirroring.childrenInherit: true

        RowLayout {
            anchors.fill: parent
            anchors.margins: 16
            spacing: 16

            ListView {
                id: toolList
                objectName: "tools"
                Layout.preferredWidth: Math.round(180 * textSize.scale)
                Layout.fillHeight: true
                clip: true
                spacing: 2
                model: win.tools
                currentIndex: win.toolIndex
                delegate: Rectangle {
                    id: entry
                    required property int index
                    required property var modelData
                    readonly property bool current: ListView.isCurrentItem
                    width: ListView.view.width
                    height: Math.round(40 * textSize.scale)
                    radius: Math.min(4, theme.radius)
                    color: current ? theme.accent : over.containsMouse ? win.line : "transparent"

                    Label {
                        anchors.left: parent.left
                        anchors.right: number.left
                        anchors.margins: 12
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.modelData.name
                        horizontalAlignment: Text.AlignLeft
                        color: entry.current ? theme.accentForeground : theme.foreground
                        elide: Text.ElideRight
                    }
                    Label {
                        id: number
                        anchors.right: parent.right
                        anchors.rightMargin: 12
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.index + 1
                        font.pixelSize: win.smallPixels
                        color: entry.current ? theme.accentForeground : win.quiet
                    }
                    MouseArea {
                        id: over
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: win.pick(entry.index)
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    Layout.minimumHeight: 36
                    spacing: 8

                    Repeater {
                        model: win.tool.modes
                        delegate: Plain {
                            required property int index
                            required property string modelData
                            objectName: "mode" + index
                            text: modelData
                            highlighted: backend.mode === index
                            onClicked: backend.mode = index
                        }
                    }
                    Label {
                        visible: win.tool.modes.length === 0
                        text: win.tool.name
                        font.bold: true
                    }
                    Item { Layout.fillWidth: true }
                    Plain {
                        id: language
                        objectName: "language"
                        visible: backend.tool === "format"
                        Layout.preferredWidth: Math.round(210 * textSize.scale)
                        text: win.languages.find(each => each.id === backend.language).name + "  ▾"
                        onClicked: picker.opened ? picker.close() : picker.open()

                        Popup {
                            id: picker
                            objectName: "picker"
                            y: language.height + 4
                            width: language.width
                            height: Math.min(implicitHeight, win.height - 80)
                            padding: 6
                            focus: true
                            // A press on the button is the button's to handle,
                            // or it would close the list and open it again.
                            closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                            background: Rectangle {
                                color: theme.background
                                border.color: win.line
                                radius: theme.radius
                            }

                            function choose() {
                                const picked = found.model[found.currentIndex]
                                if (!picked)
                                    return
                                backend.language = picked.id
                                close()
                            }
                            onAboutToShow: {
                                search.text = ""
                                found.currentIndex = win.languages.findIndex(each => each.id === backend.language)
                            }
                            onOpened: search.forceActiveFocus()
                            onClosed: win.focusTool()

                            contentItem: ColumnLayout {
                                spacing: 6
                                LayoutMirroring.enabled: win.rightToLeft
                                LayoutMirroring.childrenInherit: true

                                TextField {
                                    id: search
                                    objectName: "search"
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: Math.round(36 * textSize.scale)
                                    focus: true
                                    leftPadding: 10
                                    rightPadding: 10
                                    topPadding: 0
                                    bottomPadding: 0
                                    verticalAlignment: TextInput.AlignVCenter
                                    font.pixelSize: win.textPixels
                                    background: Rectangle {
                                        color: theme.colors.lighter_background || theme.background
                                        border.color: search.activeFocus ? theme.accent : win.line
                                        radius: Math.min(4, theme.radius)
                                    }
                                    onAccepted: picker.choose()
                                    Keys.onDownPressed: found.incrementCurrentIndex()
                                    Keys.onUpPressed: found.decrementCurrentIndex()

                                    // Material would float its own placeholder over the border.
                                    Label {
                                        anchors.fill: parent
                                        anchors.leftMargin: 10
                                        anchors.rightMargin: 10
                                        verticalAlignment: Text.AlignVCenter
                                        horizontalAlignment: Text.AlignLeft
                                        visible: search.length === 0 && search.preeditText === ""
                                        text: qsTr("Search")
                                        color: win.quiet
                                    }
                                }
                                ListView {
                                    id: found
                                    objectName: "found"
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    implicitHeight: contentHeight
                                    visible: count > 0
                                    clip: true
                                    boundsBehavior: Flickable.StopAtBounds
                                    model: win.findLanguages(search.text)
                                    onModelChanged: currentIndex = 0
                                    delegate: Rectangle {
                                        id: option
                                        required property int index
                                        required property var modelData
                                        width: ListView.view.width
                                        height: Math.round(34 * textSize.scale)
                                        radius: Math.min(4, theme.radius)
                                        color: ListView.isCurrentItem ? win.line : "transparent"

                                        Label {
                                            anchors.fill: parent
                                            anchors.leftMargin: 10
                                            anchors.rightMargin: 10
                                            verticalAlignment: Text.AlignVCenter
                                            horizontalAlignment: Text.AlignLeft
                                            text: option.modelData.name
                                            color: option.modelData.id === backend.language ? theme.accent : theme.foreground
                                            elide: Text.ElideRight
                                        }
                                        MouseArea {
                                            anchors.fill: parent
                                            hoverEnabled: true
                                            onPositionChanged: found.currentIndex = option.index
                                            onClicked: { found.currentIndex = option.index; picker.choose() }
                                        }
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    Layout.margins: 10
                                    visible: found.count === 0
                                    text: qsTr("No language matches")
                                    wrapMode: Text.Wrap
                                    color: win.quiet
                                }
                            }
                        }
                    }
                    Label {
                        visible: win.generates
                        text: qsTr("Amount")
                        color: win.quiet
                    }
                    TextField {
                        id: amount
                        objectName: "amount"
                        visible: win.generates
                        Layout.preferredWidth: Math.round(64 * textSize.scale)
                        Layout.preferredHeight: 36
                        topPadding: 0
                        bottomPadding: 0
                        leftPadding: 10
                        rightPadding: 10
                        horizontalAlignment: TextInput.AlignHCenter
                        verticalAlignment: TextInput.AlignVCenter
                        font.pixelSize: win.textPixels
                        inputMethodHints: Qt.ImhDigitsOnly
                        validator: IntValidator { bottom: 1; top: 1000; locale: "C" }
                        text: "4"
                        background: Rectangle {
                            color: theme.colors.lighter_background || theme.background
                            border.color: amount.activeFocus ? theme.accent : win.line
                            radius: theme.radius
                        }
                        onTextEdited: if (acceptableInput) backend.amount = parseInt(text)
                        // Left empty, it goes back to the amount it last had.
                        onActiveFocusChanged: if (!activeFocus) text = backend.amount
                        Keys.onUpPressed: backend.amount += 1
                        Keys.onDownPressed: backend.amount -= 1
                        Connections {
                            target: backend
                            function onAmountChanged() {
                                if (parseInt(amount.text) !== backend.amount)
                                    amount.text = backend.amount
                            }
                        }
                    }
                    Plain {
                        visible: win.generates
                        text: qsTr("New")
                        onClicked: backend.regenerate()
                    }
                }

                Pane {
                    visible: !win.generates
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredHeight: 100
                    border.color: input.activeFocus ? theme.accent : win.line

                    ScrollView {
                        anchors.fill: parent
                        anchors.margins: 1
                        TextArea {
                            id: input
                            objectName: "input"
                            background: null
                            padding: 12
                            // Material sets its own, for a label it isn't showing.
                            topPadding: 12
                            bottomPadding: 12
                            font.family: "monospace"
                            font.pixelSize: win.textPixels
                            textFormat: TextEdit.PlainText
                            wrapMode: TextEdit.Wrap
                            selectByMouse: true
                            onTextChanged: backend.readInput(textDocument)
                        }
                    }
                    Label {
                        anchors.fill: parent
                        anchors.margins: 13
                        visible: input.length === 0 && input.preeditText === ""
                        text: win.tool.hint
                        horizontalAlignment: Text.AlignLeft
                        wrapMode: Text.Wrap
                        color: win.quiet
                    }
                }

                Pane {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredHeight: 100

                    ScrollView {
                        anchors.fill: parent
                        anchors.margins: 1
                        visible: backend.rows.length === 0
                        TextArea {
                            objectName: "output"
                            readOnly: true
                            background: null
                            padding: 12
                            // Material sets its own, for a label it isn't showing.
                            topPadding: 12
                            bottomPadding: 12
                            font.family: "monospace"
                            font.pixelSize: win.textPixels
                            textFormat: TextEdit.PlainText
                            wrapMode: TextEdit.Wrap
                            selectByMouse: true
                            text: backend.output
                        }
                    }

                    ListView {
                        id: rows
                        objectName: "rows"
                        anchors.fill: parent
                        anchors.margins: 6
                        clip: true
                        spacing: 2
                        ScrollBar.vertical: ScrollBar {}
                        // A new model resets the index, which would lose the
                        // picked row on every key typed.
                        property int kept: 0
                        function pick(index) {
                            kept = Math.max(0, Math.min(index, count - 1))
                            currentIndex = Math.min(kept, count - 1)
                        }
                        model: backend.rows
                        onModelChanged: currentIndex = Math.min(kept, count - 1)
                        delegate: Rectangle {
                            id: result
                            required property int index
                            required property var modelData
                            width: ListView.view.width
                            height: value.implicitHeight + (name.visible ? name.implicitHeight + 4 : 0) + 16
                            radius: Math.min(4, theme.radius)
                            color: ListView.isCurrentItem ? win.line : "transparent"

                            Label {
                                id: name
                                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 8 }
                                visible: text !== ""
                                text: result.modelData.label
                                font.pixelSize: win.smallPixels
                                color: win.quiet
                            }
                            Label {
                                id: value
                                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 8 }
                                text: result.modelData.value
                                textFormat: Text.PlainText
                                font.family: "monospace"
                                wrapMode: Text.WrapAnywhere
                            }
                            MouseArea {
                                anchors.fill: parent
                                onClicked: { rows.pick(result.index); backend.copy(result.index) }
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Label {
                        objectName: "status"
                        horizontalAlignment: Text.AlignLeft
                        Layout.fillWidth: true
                        text: copiedFor.running ? qsTr("Copied") : backend.error || backend.note || qsTr("F1 shows the shortcuts")
                        color: !copiedFor.running && backend.error ? (theme.colors.red || theme.foreground) : win.quiet
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                    }
                    Plain {
                        visible: !win.generates
                        enabled: win.hasResult
                        text: qsTr("Use as input")
                        onClicked: win.useResult()
                    }
                    Plain {
                        objectName: "copyAll"
                        visible: win.generates
                        text: qsTr("Copy all")
                        onClicked: backend.copyAll()
                    }
                    Plain {
                        objectName: "copy"
                        highlighted: true
                        enabled: win.hasResult
                        text: qsTr("Copy")
                        onClicked: backend.copy(Math.max(0, rows.currentIndex))
                    }
                }
            }
        }
    }

    Popup {
        id: help
        objectName: "help"
        anchors.centerIn: Overlay.overlay
        modal: true
        focus: true
        padding: 24
        background: Rectangle {
            color: theme.background
            border.color: win.line
            radius: theme.radius
        }

        ColumnLayout {
            spacing: 8
            // A popup is not an Item and doesn't inherit the window's
            // mirroring, so its content opts in.
            LayoutMirroring.enabled: win.rightToLeft
            LayoutMirroring.childrenInherit: true

            Repeater {
                model: [
                    { keys: "Ctrl+1 … 7", action: qsTr("Pick a tool") },
                    { keys: "Ctrl+Tab", action: qsTr("Next tool") },
                    { keys: "Ctrl+M", action: qsTr("Switch between the tool's modes") },
                    { keys: "Ctrl+E", action: qsTr("Pick the language to format") },
                    { keys: "Ctrl+Enter", action: qsTr("Copy the result") },
                    { keys: "Ctrl+Shift+Enter", action: qsTr("Copy all UUIDs") },
                    { keys: "Ctrl+↑ / ↓", action: qsTr("Pick which row to copy") },
                    { keys: "Ctrl+I", action: qsTr("Use the result as input") },
                    { keys: "Ctrl+G", action: qsTr("Make new UUIDs") },
                    { keys: "Ctrl+L", action: qsTr("Clear the input") },
                    { keys: "F1", action: qsTr("Show or hide the shortcuts") },
                    { keys: "Ctrl+W", action: qsTr("Close the window") },
                    { keys: "Ctrl+Q", action: qsTr("Quit") }
                ]
                delegate: RowLayout {
                    required property var modelData
                    spacing: 24

                    Label {
                        Layout.preferredWidth: Math.round(130 * textSize.scale)
                        text: modelData.keys
                        color: theme.accent
                        font.bold: true
                    }
                    Label { text: modelData.action }
                }
            }
        }
    }
}

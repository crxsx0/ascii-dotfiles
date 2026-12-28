import QtQuick

Rectangle {
    id: root
    width: 1920
    height: 1080
    color: "#222222"

    readonly property color dark: "#080808"
    readonly property color dim: "#666666"
    readonly property color muted: "#aaaaaa"
    readonly property color light: "#e1e1e1"
    readonly property string mono: "JetBrains Mono"
    readonly property real unit: height / 1080

    property int session: Math.max(0, sessionModel.lastIndex)
    property string sessionName: ""
    property string message: ""

    function login() {
        message = "checking..."
        sddm.login(user.text, password.text, session)
    }

    Connections {
        target: sddm
        function onLoginFailed() {
            root.message = "wrong password"
            password.text = ""
            password.forceActiveFocus()
        }
    }

    // Exposes the name of the selected session
    Repeater {
        model: sessionModel
        delegate: Item {
            readonly property bool selected: index === root.session
            onSelectedChanged: if (selected) root.sessionName = model.name
            Component.onCompleted: if (selected) root.sessionName = model.name
        }
    }

    component Label: Text {
        color: root.muted
        font.family: root.mono
        font.pixelSize: 20 * root.unit
    }

    component Action: Label {
        signal triggered
        color: area.containsMouse ? root.dark : root.muted
        Rectangle {
            anchors.fill: parent
            z: -1
            color: area.containsMouse ? root.light : "transparent"
        }
        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: parent.triggered()
        }
    }

    component Field: Rectangle {
        property alias text: input.text
        property alias echoMode: input.echoMode
        property alias next: input.nextItem
        property string hint: ""
        signal accepted
        function focusInput() { input.forceActiveFocus() }
        width: 420 * root.unit
        height: 48 * root.unit
        color: root.dark
        border.width: 1
        border.color: input.activeFocus ? root.light : root.dim
        TextInput {
            id: input
            property Item nextItem: null
            anchors.fill: parent
            anchors.leftMargin: 14 * root.unit
            anchors.rightMargin: 14 * root.unit
            verticalAlignment: TextInput.AlignVCenter
            clip: true
            color: root.light
            selectionColor: root.light
            selectedTextColor: root.dark
            font.family: root.mono
            font.pixelSize: 20 * root.unit
            passwordCharacter: "*"
            onAccepted: parent.accepted()
        }
        Label {
            anchors.verticalCenter: parent.verticalCenter
            x: 14 * root.unit
            color: root.dim
            text: parent.hint
            visible: input.text === ""
        }
    }

    Image {
        source: "penguin.png"
        height: 880 * root.unit
        width: height * sourceSize.width / sourceSize.height
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        anchors.rightMargin: 120 * root.unit
        smooth: true
        mipmap: true
    }

    Column {
        x: 120 * root.unit
        anchors.verticalCenter: parent.verticalCenter
        spacing: 16 * root.unit

        Label {
            id: clock
            color: root.light
            font.pixelSize: 146 * root.unit
            font.bold: true
        }
        Label { id: date; bottomPadding: 24 * root.unit }

        Field {
            id: user
            hint: "user"
            text: userModel.lastUser
            onAccepted: password.focusInput()
        }
        Field {
            id: password
            hint: "password"
            echoMode: TextInput.Password
            onAccepted: root.login()
            function forceActiveFocus() { focusInput() }
        }
        Label {
            // Warnings that explain most "wrong password" surprises
            text: root.message !== "" ? "[ " + root.message + " ]"
                : keyboard.capsLock ? "[ caps lock is on ]"
                : !keyboard.numLock ? "[ num lock is off ]"
                : " "
            color: root.light
        }
    }

    Row {
        x: 120 * root.unit
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 40 * root.unit
        spacing: 24 * root.unit

        Action {
            text: "[" + root.sessionName + "]"
            onTriggered: root.session = (root.session + 1) % sessionModel.rowCount()
        }
        Action { text: "[reboot]"; visible: sddm.canReboot; onTriggered: sddm.reboot() }
        Action { text: "[shutdown]"; visible: sddm.canPowerOff; onTriggered: sddm.powerOff() }
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            const now = new Date()
            clock.text = Qt.formatTime(now, "HH:mm")
            date.text = Qt.formatDate(now, "[yyyy-MM-dd] dddd").toLowerCase()
        }
    }

    Component.onCompleted: user.text === "" ? user.focusInput() : password.focusInput()
}

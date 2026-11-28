import java.util.List;

class W {
    List raw;

    void m() {
        new Old().old();
    }
}

class Old {
    @Deprecated
    void old() {
    }
}

class Later {
    List later;
}

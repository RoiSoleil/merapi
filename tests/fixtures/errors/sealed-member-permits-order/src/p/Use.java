package p;

class Use {
    void a() {
        int x = "s";
    }

    Old c() {
        return null;
    }

    sealed interface S permits Use {
    }

    sealed class T permits Use {
    }

    Old d() {
        return null;
    }
}

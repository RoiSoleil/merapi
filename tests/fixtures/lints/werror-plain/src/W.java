class W {
    void m() {
        new Old().gone();
    }
}

class Old {
    @Deprecated(forRemoval = true)
    void gone() {
    }
}

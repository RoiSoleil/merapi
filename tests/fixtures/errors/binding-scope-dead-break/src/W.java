class W {
    void m(Object o) {
        while (!(o instanceof String s)) {
            return;
            break;
        }
        s.length();
    }
    void n(Object o) {
        while (!(o instanceof String s)) {
            if (o == null) break;
            return;
        }
        s.length();
    }
    void p(Object o) {
        for (;;) {
            if (!(o instanceof String s)) {
                throw new RuntimeException();
            }
            s.length();
            break;
        }
    }
    void q(Object o) {
        do {
            continue;
        } while (!(o instanceof String s));
        s.length();
    }
}

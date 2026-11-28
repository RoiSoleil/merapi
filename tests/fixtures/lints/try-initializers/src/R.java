class R {
    static class Res implements AutoCloseable {
        Res() {
        }

        Res(Res inner) {
        }

        public void close() {
        }
    }

    static {
        try (Res b = new Res()) {
        }
    }

    {
        try (Res a = new Res()) {
        }
    }

    Runnable run = () -> {
        try (Res c = new Res()) {
        }
    };

    static Runnable shared = () -> {
        try (Res d = new Res(); Res e = new Res(d)) {
            e.hashCode();
        }
    };

    void m() {
        try (Res in = new Res(); Res wrapped = new Res(in)) {
            wrapped.hashCode();
        }
        try (Res first = new Res(); Res second = new Res()) {
            second.hashCode();
        }
        Runnable inner = () -> {
            try (Res f = new Res()) {
            }
        };
    }
}

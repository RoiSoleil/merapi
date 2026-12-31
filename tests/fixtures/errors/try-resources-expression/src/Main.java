class Main implements AutoCloseable {
    void m() {
        Main v = this;
        Main[] arr = { this };
        try (this) {
        }
        try (v) {
        }
        try ((v)) {
        }
        try (arr[0]) {
        }
        try (arr == null ? v : v) {
        }
        try ((Main) null) {
        }
        try (String.class) {
        }
        try (super.toString()) {
        }
    }

    class Inner implements AutoCloseable {
        void m() {
            try (Main.this) {
            }
        }

        public void close() {
        }
    }

    public void close() {
    }
}

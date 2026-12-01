class O {
    void a(String... s) {
    }

    void b(String[] s) {
    }

    static class P extends O {
        void a(String[] s) {
        }

        void b(String... s) {
        }
    }
}

class T {
    record R<E>(E... args) {
        @SafeVarargs
        R {
        }
    }

    record S(String... args) {
        @SafeVarargs
        S {
        }
    }

    record U<E>(E... args) {
        @java.lang.SafeVarargs
        public U {
        }
    }
}

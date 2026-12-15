import java.util.List;

class T<X> {
    record Point<E>(E... args) {}

    record Safe<E>(@SafeVarargs E... args) {
        public E[] args() {
            return args;
        }
    }

    record Lists(List<String>... lists) {}

    record Plain(String... names) {}

    @SuppressWarnings("unchecked")
    record Quiet<E>(E... args) {}

    record Compact<E>(java.lang.String s, E... args) {
        Compact {
        }
    }

    record Generic<E>(List<String> l, java.util.List<E>... args) {
        Generic {
        }
    }

    public static record Modified<E>(E... args) {}

    @Deprecated
    record Annotated<E>(E... args) {}

    record Explicit<E>(String s, E... args) {
        Explicit(String s, E... args) {
            this.s = s;
            this.args = args;
        }
    }
}

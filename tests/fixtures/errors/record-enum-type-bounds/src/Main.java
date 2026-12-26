interface A<T extends Number> {
}

interface G<T extends Comparable<T>> {
}

record Super() implements A<String> {
}

record Variable<T>() implements Runnable, A<T> {
    public void run() {
    }
}

enum Level implements G<Object>, A<Integer> {
    LOW, HIGH
}

record Component(A<String> a, java.util.List<A<String>> b) {
    Component {
    }
}

class Main {
    void local() {
        record Local() implements A<String> {
        }
        enum E implements A<String> {
        }
    }
}

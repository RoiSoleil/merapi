public class Main {
    enum Color { RED, GREEN }

    void local() {
        enum Local { A }
    }

    void labels(Color c) {
        switch (c) {
            case Color.RED:
                break;
            case GREEN:
                break;
        }
    }

    void varargs(int... values[]) {}

    void nested(String[]... values[][]) {}
}

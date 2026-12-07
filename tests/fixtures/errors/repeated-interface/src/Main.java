public class Main {
    interface I<E> {}

    static class Twice implements I<String>, I<String> {}

    interface Both extends Runnable, java.lang.Runnable {}

    enum E implements Runnable, Runnable {
        A;

        public void run() {}
    }
}

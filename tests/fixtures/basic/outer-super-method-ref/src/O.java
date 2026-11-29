import java.util.function.Supplier;

public class O extends Thread {
    @Override
    public String toString() {
        return "O";
    }

    class In {
        String call() {
            return O.super.toString().substring(0, 6);
        }

        String ref() {
            Supplier<String> s = O.super::toString;
            return s.get().substring(0, 6);
        }
    }

    public static void main(String[] args) {
        In i = new O().new In();
        System.out.println(i.call() + " " + i.ref());
    }
}

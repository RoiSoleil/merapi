public class Main {
    static class B<T> {
        T t;
    }

    static class C extends B<Integer> {
        int assign() {
            t = 7;
            t -= (t = 900);
            return t;
        }

        int cast() {
            t = 7;
            t -= (int) (t = 900);
            return t;
        }
    }

    public static void main(String[] args) {
        System.out.println(new C().assign() + " " + new C().cast());
    }
}

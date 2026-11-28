public class Main {
    interface I {
        String toString();
    }

    interface J extends I {}

    interface K {}

    record R(int v) implements J, K {}

    static String show(I i, J j, K k) {
        return i.toString() + " " + j.toString() + " " + k.toString() + " " + k.hashCode() + " "
                + k.equals(j) + " " + k.getClass().getSimpleName();
    }

    public static void main(String[] args) {
        R r = new R(3);
        System.out.println(show(r, r, r));
    }
}

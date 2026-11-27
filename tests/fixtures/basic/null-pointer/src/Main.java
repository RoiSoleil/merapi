public class Main {
    String name;
    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.name);
        int[] a = new int[2];
        try_index(a);
    }
    static void try_index(int[] a) {
        System.out.println(a.length);
        a[2] = 1;
    }
}

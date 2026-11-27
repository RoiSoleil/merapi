public class Main {
    static int[] table = new int[10];
    static final int SIZE;
    static String order = "";
    static {
        for (int i = 0; i < table.length; i++) table[i] = i * 3;
        order += "first ";
    }
    static int late = compute();
    static {
        SIZE = table.length + late;
        order += "second";
    }
    static int compute() {
        order += "compute ";
        return 5;
    }
    public static void main(String[] args) {
        System.out.println(table[9] + " " + SIZE + " " + late);
        System.out.println(order);
    }
}

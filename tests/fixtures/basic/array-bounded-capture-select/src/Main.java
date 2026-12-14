import java.util.ArrayList;
import java.util.List;

public class Main {
    static int len(List<? extends int[]> l) {
        return l.get(0).length;
    }

    static String name(List<? extends int[]> l) {
        return l.get(0).getClass().getSimpleName();
    }

    static int first(List<? extends int[]> l) {
        return ((int[]) l.get(0).clone())[0];
    }

    public static void main(String[] args) {
        List<int[]> l = new ArrayList<>();
        l.add(new int[] {4, 5, 6});
        System.out.println(len(l));
        System.out.println(name(l));
        System.out.println(first(l));
    }
}

import java.util.Arrays;

public class Main {
    public static void main(String[] args) {
        Arrays.stream(Problem.class.getDeclaredMethods()).map(m -> m.getName()).sorted().forEach(System.out::println);
        Arrays.stream(Problem.class.getDeclaredFields()).map(f -> f.getName()).sorted().forEach(System.out::println);
    }
}

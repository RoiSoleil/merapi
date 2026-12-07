import java.util.List;

public class Main {
    var field;

    List<var> list;

    public static void main(String[] args) {
        var x = 1;
        for (var s : args) {
            System.out.println(s);
        }
        Runnable r = () -> {
            var y = 2;
        };
        System.out.println(x);
    }
}

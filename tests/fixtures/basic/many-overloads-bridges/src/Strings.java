import java.util.List;
import java.util.Set;

public class Strings extends Adapter<String, Integer> {
    @Override
    public String visit(int a) {
        return "int";
    }
    @Override
    public String visit(Integer c, String s) {
        return "context first";
    }
    @Override
    public String visit(String s, Integer c) {
        return "context last";
    }
    @Override
    public <S> String visit(List<S> a, S s) {
        return "generic";
    }
    @Override
    public <S extends Number> String visit(S a, S s, Integer c) {
        return "bounded";
    }
    @Override
    public String visit(Iterable<String> a) {
        return "iterable";
    }
    @Override
    public String visit(Integer c, int x, int y) {
        return "default";
    }
    @Override
    void local(Integer c) {
        System.out.println("local");
    }
}

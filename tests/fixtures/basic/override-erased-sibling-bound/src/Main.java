import java.util.ArrayList;
import java.util.List;

interface Repo<T> {
    <S extends T, U extends S> U save(U u);

    <S extends T, U extends S> List<U> saveAll(List<U> all);
}

interface StringRepo extends Repo<String> {
    @Override
    @SuppressWarnings("unchecked")
    String save(String s);
}

class StringRepoImpl implements StringRepo {
    @Override
    public String save(String s) {
        return s + "!";
    }

    @Override
    @SuppressWarnings("unchecked")
    public List saveAll(List all) {
        return new ArrayList<>(all);
    }
}

public class Main {
    public static void main(String[] args) {
        Repo<String> repo = new StringRepoImpl();
        System.out.println(repo.save("a") + " " + repo.saveAll(List.of("b")));
    }
}

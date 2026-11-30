import java.util.List;
import java.util.Optional;

interface CrudRepository<T, ID> {
    <S extends T> Optional<S> save(S entity);

    <S extends T> List<S> saveAll(Iterable<S> entities);
}

interface AirportRepository extends CrudRepository<String, Long> {
    @Override
    @SuppressWarnings("unchecked")
    Optional<String> save(String a);
}

class AirportRepositoryImpl implements AirportRepository {
    @Override
    public Optional<String> save(String a) {
        return Optional.of(a + "!");
    }

    @Override
    public <S extends String> List<S> saveAll(Iterable<S> entities) {
        return List.of();
    }
}

public class Main {
    public static void main(String[] args) {
        CrudRepository<String, Long> repo = new AirportRepositoryImpl();
        System.out.println(repo.save("a").get() + " " + new AirportRepositoryImpl().save("b").get());
    }
}

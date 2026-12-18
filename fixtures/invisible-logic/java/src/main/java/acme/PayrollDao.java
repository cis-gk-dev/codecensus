package acme;

import java.lang.reflect.Method;
import java.sql.Connection;
import java.sql.PreparedStatement;
import org.apache.ibatis.annotations.Select;
import org.springframework.context.annotation.Bean;
import org.springframework.data.jpa.repository.Query;

// Class.forName("acme.CommentedOut") and "SELECT * FROM commented_table" are comments.
public class PayrollDao {
    @Query("SELECT p FROM Payroll p WHERE p.status = :status")
    java.util.List<Object> open() { return null; }

    @Select("SELECT * FROM payroll_secret_table WHERE id = #{id}")
    Object byId(int id) { return null; }

    @Bean
    Object clock() { return null; }

    Object load(Connection con, String suffix) throws Exception {
        PreparedStatement ps = con.prepareStatement("DELETE FROM payroll_secret_table WHERE id = ?");
        con.createStatement();
        Class<?> fixed = Class.forName("acme.SecretFixedClass");
        Class<?> built = Class.forName("acme." + suffix);
        Method m = fixed.getMethod("secretMethodName", String.class);
        m.invoke(fixed.newInstance(), "x");
        String label = "Select an option";
        return built;
    }
}
